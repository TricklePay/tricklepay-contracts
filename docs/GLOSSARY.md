# Streaming Terms Glossary

| Term | Definition | Entry point |
| --- | --- | --- |
| **Vested** | The amount earned by elapsed linear vesting schedule time, subject to start and cliff rules. | `vested`, `vested_at` |
| **Withdrawable** | The vested amount that remains after already withdrawn funds. | `withdrawable`, `withdrawable_many` |
| **Locked** | The portion of `total_amount` that has not yet vested. | `locked` |
| **Cliff** | A schedule timestamp; before it, no newly vested amount is withdrawable. | `create_stream`, `create_stream_with_reference`, `create_streams` schedule fields |
| **Escrow** | The contract-held token balance backing a stream's full `total_amount`. | `create_stream`, `create_stream_with_reference`, `create_streams`, `get_stream` |
| **Settlement** | The cancellation or final close-out accounting of vested, refunded, and remaining escrow values. | `cancel`, `cancel_preview`, `StreamStatus` |

The names above match the contract ABI and Rust types: `vested` and
`withdrawable` are entry-point names, `cliff_time` is the schedule field,
`escrow` is represented by contract-held token balances backing `Stream`,
and settlement is performed by cancellation/final lifecycle entry points.
