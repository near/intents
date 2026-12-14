/// The approved code hash and download URL read from the same contract state.
#[serde_with::serde_as]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schemars-v0_8", derive(schemars::JsonSchema))]
pub struct CodeMetadata {
    pub code_url: String,
    #[serde_as(as = "::serde_with::hex::Hex")]
    pub code_hash: [u8; 32],
}
