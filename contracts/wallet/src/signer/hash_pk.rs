use borsh::{BorshDeserialize, BorshSerialize};
use defuse_nep641::OffchainMessage;
use near_digest::{
    FixedOutput, HashMarker, Update,
    digest::{array::ArraySize, common::OutputSize},
};

use crate::{
    RequestMessage, SignatureSchema,
    schema::hash_pk::{HashPk, PublicKeyHash},
    signer::{Proof, WalletSigner},
};

pub struct HashedPublicKeySigner<W>(W);

impl<W, S, H> WalletSigner<HashPk<S, H>> for HashedPublicKeySigner<W>
where
    S: SignatureSchema<PublicKey: BorshSerialize + BorshDeserialize>,
    W: WalletSigner<S>,
    H: FixedOutput + Update + Default + HashMarker,
    <OutputSize<H> as ArraySize>::ArrayType<u8>: PartialEq,
{
    type Error = W::Error;

    fn public_key(&self) -> PublicKeyHash<H> {
        PublicKeyHash::hash_borsh(self.0.public_key())
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Proof, Self::Error> {
        let proof = self.0.sign_request_msg(msg).await?;
        let mut p = borsh::to_vec(&self.0.public_key()).expect("borsh: failed to serialize");
        p.extend(proof);
        Ok(p)
    }

    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> Result<Proof, Self::Error> {
        todo!()
    }
}
