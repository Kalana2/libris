// Shapes of the JSON the Rust API sends. They mirror `src/web/dto.rs`; keep
// the two in step when either changes.

/** A book's state, as `status_name()` in `dto.rs` spells it. */
export type BookStatus = 'available' | 'borrowed' | 'lost' | 'damaged'
