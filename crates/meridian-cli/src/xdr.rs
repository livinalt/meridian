//! Minimal pure-Rust Stellar XDR (RFC 4506) and StrKey/Base64 encoder for
//! building unsigned `TransactionEnvelope` payloads for Soroban `simulateTransaction`.

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes arbitrary bytes as standard Base64 (RFC 4648) for Soroban JSON-RPC `transaction` params.
pub fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(BASE64_ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64_ALPHABET[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64_ALPHABET[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_base32(input: &str) -> Result<Vec<u8>, String> {
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    let mut out = Vec::with_capacity(input.len() * 5 / 8);

    for ch in input.bytes() {
        if ch == b'=' {
            break;
        }
        let val = BASE32_ALPHABET
            .iter()
            .position(|&c| c == ch.to_ascii_uppercase())
            .ok_or_else(|| format!("invalid base32 character: {}", ch as char))?
            as u32;

        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Decodes a Stellar StrKey (`G...` Ed25519 public key or `C...` Soroban contract ID)
/// into its 32-byte payload, verifying the version byte and CRC16-XModem checksum.
pub fn decode_strkey(strkey: &str, expected_version: u8) -> Result<[u8; 32], String> {
    let raw = decode_base32(strkey.trim())?;
    if raw.len() != 35 {
        return Err(format!("invalid strkey length: {}", raw.len()));
    }
    if raw[0] != expected_version {
        return Err(format!(
            "unexpected strkey version byte: expected {}, got {}",
            expected_version, raw[0]
        ));
    }
    let expected_crc = u16::from_le_bytes([raw[33], raw[34]]);
    let actual_crc = crc16_xmodem(&raw[..33]);
    if expected_crc != actual_crc {
        return Err("strkey CRC16 checksum mismatch".into());
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&raw[1..33]);
    Ok(key)
}

/// StrKey version byte for `G...` Ed25519 public keys (`6 << 3 = 48`).
pub const STRKEY_VERSION_ACCOUNT_ID: u8 = 6 << 3;
/// StrKey version byte for `S...` Ed25519 secret seeds (`18 << 3 = 144`).
pub const STRKEY_VERSION_SEED: u8 = 18 << 3;

/// Extracts the `Transaction` XDR body from an unsigned `TransactionV1Envelope`
/// (`ENVELOPE_TYPE_TX = 2`, trailing `signatures` count = 0u32).
pub fn extract_tx_v1_body(unsigned_envelope_xdr: &[u8]) -> Result<&[u8], String> {
    if unsigned_envelope_xdr.len() < 8 {
        return Err("unsigned envelope XDR too short".into());
    }
    if unsigned_envelope_xdr[..4] != [0, 0, 0, 2] {
        return Err("expected ENVELOPE_TYPE_TX (2)".into());
    }
    let sig_len_offset = unsigned_envelope_xdr.len() - 4;
    if unsigned_envelope_xdr[sig_len_offset..] != [0, 0, 0, 0] {
        return Err("expected unsigned envelope with 0 trailing signatures".into());
    }
    Ok(&unsigned_envelope_xdr[4..sig_len_offset])
}

/// Attaches a single `DecoratedSignature` (`hint` + 64-byte Ed25519 signature)
/// to an unsigned `TransactionV1Envelope`.
pub fn attach_signature_to_envelope(
    unsigned_envelope_xdr: &[u8],
    hint: [u8; 4],
    signature: &[u8; 64],
) -> Result<Vec<u8>, String> {
    let _ = extract_tx_v1_body(unsigned_envelope_xdr)?;
    let sig_len_offset = unsigned_envelope_xdr.len() - 4;

    let mut out = Vec::with_capacity(unsigned_envelope_xdr.len() + 72);
    out.extend_from_slice(&unsigned_envelope_xdr[..sig_len_offset]);
    // signatures: length = 1
    out.extend_from_slice(&1u32.to_be_bytes());
    // DecoratedSignature.hint: opaque[4]
    out.extend_from_slice(&hint);
    // DecoratedSignature.signature: opaque<64> (length 64 + 64 bytes)
    out.extend_from_slice(&64u32.to_be_bytes());
    out.extend_from_slice(signature);
    Ok(out)
}

#[derive(Debug, Default)]
pub struct XdrEncoder {
    buf: Vec<u8>,
}

impl XdrEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_bool(&mut self, v: bool) {
        self.write_u32(u32::from(v));
    }

    pub fn write_fixed_opaque(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        let rem = bytes.len() % 4;
        if rem != 0 {
            self.buf.resize(self.buf.len() + (4 - rem), 0);
        }
    }

    /// Encodes `PublicKey` (`PUBLIC_KEY_TYPE_ED25519 = 0`).
    pub fn write_public_key_ed25519(&mut self, key: &[u8; 32]) {
        self.write_u32(0); // PUBLIC_KEY_TYPE_ED25519
        self.write_fixed_opaque(key);
    }

    /// Encodes `MuxedAccount` (`KEY_TYPE_ED25519 = 0`).
    pub fn write_muxed_account_ed25519(&mut self, key: &[u8; 32]) {
        self.write_u32(0); // KEY_TYPE_ED25519
        self.write_fixed_opaque(key);
    }

    /// Encodes Stellar `Asset` (`ASSET_TYPE_NATIVE = 0` or `ASSET_TYPE_CREDIT_ALPHANUM4 = 1`).
    pub fn write_asset(&mut self, code: &str, issuer: Option<&[u8; 32]>) {
        match (code, issuer) {
            ("XLM", None) | (_, None) => {
                self.write_u32(0); // ASSET_TYPE_NATIVE
            }
            (code, Some(issuer_key)) => {
                if code.len() <= 4 {
                    self.write_u32(1); // ASSET_TYPE_CREDIT_ALPHANUM4
                    let mut code4 = [0u8; 4];
                    let bytes = code.as_bytes();
                    code4[..bytes.len()].copy_from_slice(bytes);
                    self.buf.extend_from_slice(&code4);
                } else {
                    self.write_u32(2); // ASSET_TYPE_CREDIT_ALPHANUM12
                    let mut code12 = [0u8; 12];
                    let bytes = code.as_bytes();
                    let len = bytes.len().min(12);
                    code12[..len].copy_from_slice(&bytes[..len]);
                    self.buf.extend_from_slice(&code12);
                }
                self.write_public_key_ed25519(issuer_key);
            }
        }
    }
}

/// Builds an unsigned Stellar `TransactionEnvelope` (`ENVELOPE_TYPE_TX = 2`) containing
/// a single `PathPaymentStrictSend` operation for SDEX routing & `simulateTransaction`.
#[allow(clippy::too_many_arguments)]
pub fn build_unsigned_path_payment_xdr(
    source_key: &[u8; 32],
    sequence_number: i64,
    fee_stroops: u32,
    send_asset_code: &str,
    send_amount: i64,
    dest_asset_code: &str,
    dest_min: i64,
    memo_text: &str,
) -> Vec<u8> {
    let mut xdr = XdrEncoder::new();

    // EnvelopeType::ENVELOPE_TYPE_TX (2)
    xdr.write_u32(2);

    // TransactionV1Envelope.tx:
    // sourceAccount: MuxedAccount
    xdr.write_muxed_account_ed25519(source_key);
    // fee: uint32
    xdr.write_u32(fee_stroops);
    // seqNum: SequenceNumber (int64)
    xdr.write_i64(sequence_number);
    // cond: Preconditions (PRECOND_NONE = 0)
    xdr.write_u32(0);
    // memo: Memo (MEMO_NONE = 0; Soroban RPC rejects transactions with memos)
    let _ = memo_text;
    xdr.write_u32(0);

    // operations: Operation<100> (length = 1)
    xdr.write_u32(1);
    // Operation.sourceAccount: optional MuxedAccount (None = false)
    xdr.write_bool(false);
    // Operation.body: OperationType::PATH_PAYMENT_STRICT_SEND (13)
    xdr.write_u32(13);
    // sendAsset: Native or Credit
    xdr.write_asset(send_asset_code, None);
    // sendAmount: int64
    xdr.write_i64(send_amount);
    // destination: MuxedAccount (self)
    xdr.write_muxed_account_ed25519(source_key);
    // destAsset
    xdr.write_asset(dest_asset_code, None);
    // destMin: int64
    xdr.write_i64(dest_min);
    // path: Asset<5> (empty = 0)
    xdr.write_u32(0);

    // Transaction.ext: v0 (0)
    xdr.write_u32(0);

    // TransactionV1Envelope.signatures: DecoratedSignature<20> (empty = 0)
    xdr.write_u32(0);

    xdr.into_bytes()
}

/// Builds a valid unsigned Stellar `TransactionEnvelope` (`ENVELOPE_TYPE_TX = 2`)
/// containing a native XLM `Payment` operation (`OperationType::PAYMENT = 1`)
/// for verifiable Testnet execution without requiring pre-existing custom trustlines.
pub fn build_unsigned_payment_xdr(
    source_key: &[u8; 32],
    sequence_number: i64,
    fee_stroops: u32,
    amount_stroops: i64,
) -> Vec<u8> {
    let mut xdr = XdrEncoder::new();

    // EnvelopeType::ENVELOPE_TYPE_TX (2)
    xdr.write_u32(2);
    // sourceAccount: MuxedAccount
    xdr.write_muxed_account_ed25519(source_key);
    // fee: uint32
    xdr.write_u32(fee_stroops);
    // seqNum: SequenceNumber (int64)
    xdr.write_i64(sequence_number);
    // cond: Preconditions (PRECOND_NONE = 0)
    xdr.write_u32(0);
    // memo: Memo (MEMO_NONE = 0)
    xdr.write_u32(0);

    // operations: Operation<100> (length = 1)
    xdr.write_u32(1);
    // Operation.sourceAccount: optional MuxedAccount (None = false)
    xdr.write_bool(false);
    // Operation.body: OperationType::PAYMENT (1)
    xdr.write_u32(1);
    // destination: MuxedAccount
    xdr.write_muxed_account_ed25519(source_key);
    // asset: ASSET_TYPE_NATIVE (0)
    xdr.write_u32(0);
    // amount: int64 (in stroops)
    xdr.write_i64(amount_stroops);

    // Transaction.ext: v0 (0)
    xdr.write_u32(0);
    // TransactionV1Envelope.signatures: DecoratedSignature<20> (empty = 0)
    xdr.write_u32(0);

    xdr.into_bytes()
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'+' => out.push_str("%2B"),
            b'/' => out.push_str("%2F"),
            b'=' => out.push_str("%3D"),
            _ => out.push(b as char),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_base64_per_rfc4648() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn decodes_and_validates_stellar_strkey_checksum() {
        // Well-known Stellar zero-key G... address:
        // GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF
        let decoded = decode_strkey(
            "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
            STRKEY_VERSION_ACCOUNT_ID,
        )
        .unwrap();
        assert_eq!(decoded, [0u8; 32]);

        // Corrupted checksum must fail
        assert!(decode_strkey(
            "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHG",
            STRKEY_VERSION_ACCOUNT_ID
        )
        .is_err());
    }

    #[test]
    fn builds_unsigned_path_payment_xdr_envelope() {
        let key = [1u8; 32];
        let bytes = build_unsigned_path_payment_xdr(
            &key,
            100,
            1_000,
            "XLM",
            5_000,
            "USDC",
            10,
            "meridian-sim",
        );
        // Starts with ENVELOPE_TYPE_TX = 2 (big-endian u32)
        assert_eq!(&bytes[..4], &[0, 0, 0, 2]);
        // XDR length is always a multiple of 4 bytes
        assert_eq!(bytes.len() % 4, 0);
        assert!(!encode_base64(&bytes).is_empty());
    }
}
