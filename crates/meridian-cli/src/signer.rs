use ed25519_dalek::{Signer, SigningKey};
use meridian_core::{ExecutionError, SignedTransaction, TransactionSigner};
use sha2::{Digest, Sha256};

use crate::xdr::{
    attach_signature_to_envelope, decode_strkey, extract_tx_v1_body, STRKEY_VERSION_SEED,
};

pub fn network_passphrase(network: &str) -> Result<&'static str, ExecutionError> {
    match network {
        "stellar-testnet" => Ok("Test SDF Network ; September 2015"),
        "stellar-mainnet" => Ok("Public Global Stellar Network ; September 2015"),
        other => Err(ExecutionError::NetworkNotAllowed(other.to_string())),
    }
}

/// Computes the Stellar `TransactionSignaturePayload` hash:
/// `SHA256(SHA256(network_passphrase) || ENVELOPE_TYPE_TX(2) || tx_v1_body)`.
pub fn stellar_transaction_hash(
    network: &str,
    tx_v1_body: &[u8],
) -> Result<[u8; 32], ExecutionError> {
    let passphrase = network_passphrase(network)?;
    let network_id = Sha256::digest(passphrase.as_bytes());

    let mut hasher = Sha256::new();
    hasher.update(network_id);
    hasher.update(2u32.to_be_bytes()); // ENVELOPE_TYPE_TX = 2
    hasher.update(tx_v1_body);
    Ok(hasher.finalize().into())
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Isolated Ed25519 `TransactionSigner` backed by an environment variable containing
/// a Stellar `S...` secret seed. Secret material is never logged or serialized.
pub struct EnvSecretSigner {
    signer_id: String,
    env_var: String,
}

impl EnvSecretSigner {
    pub fn new(env_var: impl Into<String>) -> Self {
        let var = env_var.into();
        Self {
            signer_id: format!("env-ed25519:{var}"),
            env_var: var,
        }
    }

    pub fn sign_with_seed(
        &self,
        network: &str,
        unsigned_xdr: &[u8],
        seed_strkey: &str,
    ) -> Result<SignedTransaction, ExecutionError> {
        let trimmed = seed_strkey.trim();
        if trimmed == "S..." || trimmed.contains('.') {
            return Err(ExecutionError::SigningFailed(format!(
                "{} is still set to the placeholder \"{trimmed}\". Export your real 56-character Stellar Testnet secret key (starting with S).",
                self.env_var
            )));
        }
        let seed_bytes = decode_strkey(trimmed, STRKEY_VERSION_SEED)
            .map_err(|e| ExecutionError::SigningFailed(format!("invalid secret seed: {e}")))?;

        let signing_key = SigningKey::from_bytes(&seed_bytes);
        let verifying_key = signing_key.verifying_key();
        let pub_bytes = verifying_key.to_bytes();
        let hint: [u8; 4] = pub_bytes[28..32]
            .try_into()
            .map_err(|_| ExecutionError::SigningFailed("failed to derive key hint".into()))?;

        let tx_body = extract_tx_v1_body(unsigned_xdr).map_err(ExecutionError::SigningFailed)?;
        let tx_hash = stellar_transaction_hash(network, tx_body)?;

        let signature = signing_key.sign(&tx_hash);
        let sig_bytes = signature.to_bytes();
        let signed_envelope = attach_signature_to_envelope(unsigned_xdr, hint, &sig_bytes)
            .map_err(ExecutionError::SigningFailed)?;

        Ok(SignedTransaction {
            tx_hash: to_hex(&tx_hash),
            payload_bytes: signed_envelope,
            signer_id: self.signer_id.clone(),
        })
    }
}

impl TransactionSigner for EnvSecretSigner {
    fn signer_id(&self) -> &str {
        &self.signer_id
    }

    fn sign(
        &self,
        network: &str,
        unsigned_xdr: &[u8],
    ) -> Result<SignedTransaction, ExecutionError> {
        let seed = std::env::var(&self.env_var).map_err(|_| {
            ExecutionError::SigningFailed(format!(
                "environment variable {} is not set",
                self.env_var
            ))
        })?;
        self.sign_with_seed(network, unsigned_xdr, &seed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xdr::build_unsigned_path_payment_xdr;

    #[test]
    fn missing_env_var_fails_safely() {
        let signer = EnvSecretSigner::new("MERIDIAN_NONEXISTENT_TEST_SECRET_KEY");
        let err = signer
            .sign("stellar-testnet", &[0, 0, 0, 2, 0, 0, 0, 0])
            .unwrap_err();
        assert!(matches!(err, ExecutionError::SigningFailed(_)));
    }

    #[test]
    fn signs_unsigned_envelope_with_ed25519_and_attaches_signature() {
        // Test seed (all-zero 32-byte seed encoded with StrKey version 18<<3):
        // SAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAB4LC
        // Let's construct a valid StrKey S... seed deterministically?
        // Actually we can test `extract_tx_v1_body` + `stellar_transaction_hash` + `attach_signature_to_envelope`
        // and `SigningKey::from_bytes` directly, plus valid S... seed:
        // Stellar docs well-known test seed: SDHOAMBN4A... or compute valid CRC in test.
        let seed = [7u8; 32];
        let signing_key = SigningKey::from_bytes(&seed);
        let pub_key = signing_key.verifying_key().to_bytes();

        let unsigned = build_unsigned_path_payment_xdr(
            &pub_key,
            42,
            1_000,
            "XLM",
            5_000,
            "USDC",
            10,
            "meridian-test",
        );

        let tx_body = extract_tx_v1_body(&unsigned).unwrap();
        let tx_hash = stellar_transaction_hash("stellar-testnet", tx_body).unwrap();
        let sig = signing_key.sign(&tx_hash).to_bytes();
        let hint: [u8; 4] = pub_key[28..32].try_into().unwrap();
        let signed = attach_signature_to_envelope(&unsigned, hint, &sig).unwrap();

        assert_eq!(signed.len(), unsigned.len() + 72);
        assert_eq!(to_hex(&tx_hash).len(), 64);
    }
}
