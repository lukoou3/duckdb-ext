pub mod bridge;

use bridge::ValueBridge;
use duckdb::core::DataChunkHandle;
use duckdb::core::Inserter;
use duckdb::core::LogicalTypeHandle;
use duckdb::core::LogicalTypeId;
use duckdb::vtab::{BindInfo, Value};
use duckdb::vtab::InitInfo;
use duckdb::vtab::TableFunctionInfo;
use duckdb::vtab::VTab;
use std::error::Error;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use duckdb::Connection;

#[repr(C)]
pub struct QuackBindData {
    name: String,
}

#[repr(C)]
pub struct QuackInitData {
    done: AtomicBool,
}

struct QuackTableFunction;

impl VTab for QuackTableFunction {
    type InitData = QuackInitData;
    type BindData = QuackBindData;

    fn bind(bind: &BindInfo) -> duckdb::Result<Self::BindData, Box<dyn Error>> {
        bind.add_result_column("col1", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        let value = bind.get_parameter(0);
        if value.is_null_value() {
            Ok(Self::BindData {
                name: "".to_string(),
            })
        } else {
            Ok(Self::BindData {
                name: value.to_string(),
            })
        }
    }

    fn init(_init: &InitInfo) -> duckdb::Result<Self::InitData, Box<dyn Error>> {
        Ok(Self::InitData {
            done: AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> duckdb::Result<(), Box<dyn Error>> {
        let bind = func.get_bind_data();
        let init = func.get_init_data();
        if init.done.swap(true, Ordering::Relaxed) {
            output.set_len(0);
        } else {
            let vector = output.flat_vector(0);
            vector.insert(0, format!("Hello {}", bind.name).as_str());
            output.set_len(1);
        }
        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![LogicalTypeHandle::from(LogicalTypeId::Varchar)])
    }
}


#[repr(C)]
pub struct PathFileUnrollBindData {
    path: String,
    file: String,
    sep: char,
}

#[repr(C)]
pub struct PathFileUnrollInitData {
    done: AtomicBool,
}

struct PathFileUnrollTableFunction;

impl VTab for PathFileUnrollTableFunction {
    type InitData = PathFileUnrollInitData;
    type BindData = PathFileUnrollBindData;

    fn bind(bind: &BindInfo) -> duckdb::Result<Self::BindData, Box<dyn Error>> {
        bind.add_result_column("col1", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("col2", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        let path = bind.get_parameter(0);
        let file = bind.get_parameter(1);
        let sep = bind.get_parameter(2);

        Ok(Self::BindData {
            path: if path.is_null_value() {"".to_string()} else { path.to_string() },
            file: if file.is_null_value() {"".to_string()} else { file.to_string() },
            sep: if sep.is_null_value() {'.'} else { sep.to_string().chars().next().unwrap_or('.') },
        })
    }

    fn init(_init: &InitInfo) -> duckdb::Result<Self::InitData, Box<dyn Error>> {
        Ok(Self::InitData {
            done: AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> duckdb::Result<(), Box<dyn Error>> {
        let bind = func.get_bind_data();
        let init = func.get_init_data();
        if init.done.swap(true, Ordering::Relaxed) {
            output.set_len(0);
        } else {
            let mut path_vector = output.flat_vector(0);
            let mut file_vector = output.flat_vector(1);
            let sep = bind.sep;
            let p = bind.path.as_str();
            if p.is_empty() {
                output.set_len(0);
                return Ok(());
            }
            let path = if p.ends_with(sep) {
                &p[..p.len() - 1]
            } else {
                p
            };
            let file = bind.file.as_str();
            let has_file = !file.is_empty();
            let path_contains_file = has_file && path.ends_with(file);
            let mut rows = 0;
            // 拆分路径并打印子路径
            for (i, c) in path.char_indices() {
                if c == sep && i > 0 {
                    //self.rows.push(GenericRow::new(vec![Value::string(&path[..i]), Value::null()]));
                    path_vector.insert(rows, &path[..i]);
                    file_vector.set_null(rows);
                    rows += 1;
                }
            }

            if !has_file {
                path_vector.insert(rows, path);
                file_vector.set_null(rows);
                rows += 1;
            } else {
                if path_contains_file {
                    path_vector.insert(rows, path);
                    file_vector.insert(rows, file);
                    rows += 1;
                } else{
                    path_vector.insert(rows, path);
                    file_vector.set_null(rows);
                    rows += 1;
                    // 输出path + file
                    path_vector.insert(rows, format!("{}{}{}", path, sep, file).as_str());
                    file_vector.insert(rows, file);
                    rows += 1;
                }
            }
            output.set_len(rows);
        }
        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![LogicalTypeHandle::from(LogicalTypeId::Varchar), LogicalTypeHandle::from(LogicalTypeId::Varchar), LogicalTypeHandle::from(LogicalTypeId::Varchar)])
    }
}

pub fn register_table_functions(conn: &Connection) -> Result<(), Box<dyn Error>> {
    conn.register_table_function::<QuackTableFunction>("u_quack")?;
    conn.register_table_function::<PathFileUnrollTableFunction>("u_path_file_unroll")?;
    Ok(())
}

