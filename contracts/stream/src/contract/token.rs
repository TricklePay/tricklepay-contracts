//! Token transfer helper shared by contract operations.

use soroban_sdk::{token::TokenClient, Address, Env};

/// Move `amount` of `token` from `from` to `to`.
pub(super) fn transfer(env: &Env, token: &Address, from: &Address, to: &Address, amount: i128) {
    TokenClient::new(env, token).transfer(from, to, &amount);
}
