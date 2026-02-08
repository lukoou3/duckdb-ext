pub mod table;
pub mod scalar;


use duckdb::Connection;
use duckdb_ext_macros::duckdb_extension;
use std::error::Error;

/// DuckDB extension entry point.
#[duckdb_extension]
pub fn extension_entrypoint(conn: Connection) -> Result<(), Box<dyn Error>> {
    scalar::register_scalar_function(&conn)?;
    table::register_table_functions(&conn)
}
