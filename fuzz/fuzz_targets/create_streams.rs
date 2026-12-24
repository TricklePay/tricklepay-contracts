#![no_main]

use libfuzzer_sys::fuzz_target;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token::StellarAssetClient,
    Address, Env, Vec,
};
use tricklepay_stream::{
    StreamContract, StreamContractClient, StreamInput,
};

const MAX_AMOUNT: i128 = i64::MAX as i128;

fuzz_target!(|data: &[u8]| {
    if data.len() < 25 {
        return;
    }

    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let contract_id = env.register(StreamContract, ());
    let client = StreamContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin).address();
    let sac = StellarAssetClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    sac.mint(&sender, &MAX_AMOUNT);

    let count = (data[0] as u32 % 20).max(1);
    let mut entries = Vec::new(&env);
    for index in 0..count {
        let offset = 1 + (index as usize % 20) * 24;
        if offset + 24 > data.len() {
            break;
        }
        let recipient = Address::generate(&env);
        let amount = (i128::from_le_bytes(data[offset..offset + 16].try_into().unwrap()).unsigned_abs()
            % (MAX_AMOUNT as u128)
            + 1) as i128;
        let start = u64::from_le_bytes(data[offset + 16..offset + 24].try_into().unwrap()) % 10_000;
        let end = start + (u64::from(data[(offset + 23) % data.len()] % 20) + 1);
        let cliff = start
            + (u64::from(data[offset % data.len()]) % (end - start + 1));
        entries.push_back(StreamInput {
            recipient,
            total_amount: amount,
            start_time: 1_000 + start,
            end_time: 1_000 + end,
            cliff_time: 1_000 + cliff,
        });
    }

    let before_count = client.stream_count();
    let before_contract_balance =
        soroban_sdk::token::Client::new(&env, &token_id).balance(&contract_id);
    let requested_total: i128 = entries
        .iter()
        .try_fold(0_i128, |total, entry| total.checked_add(entry.total_amount))
        .unwrap_or(i128::MAX);
    let result = client.try_create_streams(&sender, &token_id, &entries);
    let after_count = client.stream_count();
    let after_contract_balance =
        soroban_sdk::token::Client::new(&env, &token_id).balance(&contract_id);

    match result {
        Ok(Ok(ids)) => {
            assert_eq!(ids.len(), entries.len());
            assert_eq!(
                after_contract_balance,
                before_contract_balance + requested_total
            );
        }
        Ok(Err(_)) => {
            assert_eq!(after_count, before_count);
            assert_eq!(after_contract_balance, before_contract_balance);
        }
        Err(_) => {
            assert_eq!(after_count, before_count);
            assert_eq!(after_contract_balance, before_contract_balance);
        }
    }
});
