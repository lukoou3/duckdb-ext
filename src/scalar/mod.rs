use std::cmp::max;
use duckdb::{
    core::{DataChunkHandle, Inserter, LogicalTypeId},
    vscalar::{ScalarFunctionSignature, VScalar},
    Connection, Result,
};
use std::error::Error;
use duckdb::core::{FlatVector, ListVector, LogicalTypeHandle, StructVector};
use duckdb::types::DuckString;
use duckdb::vtab::arrow::WritableVector;
use libduckdb_sys::duckdb_string_t;

struct StringRepeat;

impl VScalar for StringRepeat {
    type State = ();

    unsafe fn invoke(_: &Self::State, input: &mut DataChunkHandle, output: &mut dyn WritableVector) -> Result<(), Box<dyn Error>> {
        //println!("string_repeat invoke start");
        let len = input.len();
        //println!("string_repeat len:{}", len);
        let mut output = output.flat_vector();
        /*println!("output capacity:{}", output.capacity());
        for i in 0..len {
            println!("{} row_is_null {}", i, output.row_is_null(i as u64));
        }*/
        let counts = input.flat_vector(1);
        let values = input.flat_vector(0);
        /*let values = values.as_slice_with_len::<duckdb_string_t>(len);
        let strings = values
            .iter()
            .map(|ptr| DuckString::new(&mut { *ptr }).as_str().to_string());*/
        let counts = counts.as_slice_with_len::<i32>(len);
        let mut i: u64 = 0;
        for (count, ptr) in counts.iter().zip(values.as_slice_with_len::<duckdb_string_t>(len).iter()).take(len) {
            let count = *count;
            if values.row_is_null(i) {
                output.set_null(i as usize);
            } else {
                output.insert(i as usize, DuckString::new(&mut { *ptr }).as_str().repeat(count as usize).as_str());
            }

            i += 1;
        }
        /*let rsts = output.as_slice_with_len::<duckdb_string_t>(len);
        for (row, ptr) in rsts.iter().enumerate() {
            if values.row_is_null(row as u64) {
                println!("{} row_is_null", row);
            } else {
                println!("{} row is '{}'", row , DuckString::new(&mut { *ptr }).as_str())
            }
        }*/
        //println!("string_repeat invoke end");
        Ok(())
    }

    fn signatures() -> Vec<ScalarFunctionSignature> {
        vec![ScalarFunctionSignature::exact(
            vec![
                LogicalTypeId::Varchar.into(),
                LogicalTypeId::Integer.into(),
            ],
            LogicalTypeId::Varchar.into(),
        )]
    }
}

struct StringArray;

impl VScalar for StringArray {
    type State = ();

    unsafe fn invoke(_: &Self::State, input: &mut DataChunkHandle, output: &mut dyn WritableVector) -> Result<(), Box<dyn Error>> {
        //println!("string_array invoke start");
        let len = input.len();
        println!("input_array len:{}", len);
        let mut output = output.list_vector();
        //println!("output len:{}", output.len());
        let counts = input.flat_vector(1);
        let values = input.list_vector(0);
        println!("values list_vector len:{}", values.len());
        let values_null = input.flat_vector(0);
        let elements = values.child(values.len());
        let elements_str = elements.as_slice::<duckdb_string_t>();
        let counts = counts.as_slice_with_len::<i32>(len);
        //println!("values len:{}", values.len());
        //println!("output len:{}", output.len());
        let mut output_elements = output.child(values.len());
        for (i, &count) in counts.iter().enumerate() {
            let (offset, length) = values.get_entry(i);
            //println!("{}: [{}, {}]", i, offset, length);
            for idx in offset..offset + length {
                if elements.row_is_null(idx as u64) {
                    output_elements.set_null(idx);
                    continue;
                }
                let ptr = &elements_str[idx];
                //println!("{} idx is '{}'", idx , DuckString::new(&mut { *ptr }).as_str());
                output_elements.insert(idx , DuckString::new(&mut { *ptr }).as_str().repeat(max(count as usize, 0)).as_str());
            }
            if values_null.row_is_null(i as u64) {
                output.set_null(i);
            } else {
                output.set_entry(i, offset, length);
            }
        }
        output.set_len(len);
        //println!("output len:{}", output.len());
        //println!("string_array invoke end");
        Ok(())
    }

    fn signatures() -> Vec<ScalarFunctionSignature> {
        vec![ScalarFunctionSignature::exact(
            vec![
                LogicalTypeHandle::list(&LogicalTypeId::Varchar.into()),
                LogicalTypeId::Integer.into(),
            ],
            LogicalTypeHandle::list(&LogicalTypeId::Varchar.into()),
        )]
    }

}


struct PathFileUnrollToArray;

impl VScalar for PathFileUnrollToArray {
    type State = ();

    unsafe fn invoke(_: &Self::State, input: &mut DataChunkHandle, output: &mut dyn WritableVector) -> Result<(), Box<dyn Error>> {
        let len = input.len();
        //println!("len:{}", len);
        let paths = input.flat_vector(0);
        let files = input.flat_vector(1);
        let seps = input.flat_vector(2);
        let mut i: u64 = 0;
        let mut rows = 0;
        let mut offset = 0;
        let empty_str = "".to_string();
        let mut rsts: Vec<(String, String)> = Vec::with_capacity(len * 5);
        let mut offset_lengths: Vec<(usize, usize)> = Vec::with_capacity(len);

        for ((path_ptr, file_ptr), sep_ptr) in paths.as_slice_with_len::<duckdb_string_t>(len).iter().zip(
            files.as_slice_with_len::<duckdb_string_t>(len).iter()).zip(seps.as_slice_with_len::<duckdb_string_t>(len).iter()).take(len) {
            let p = if paths.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *path_ptr }).as_str().to_string()  };
            let file = if files.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *file_ptr }).as_str().to_string()  };
            let sep = if seps.row_is_null(i) {'.'} else { DuckString::new(&mut { *sep_ptr }).as_str().chars().next().unwrap_or('.')  };
            if p.is_empty() {
                offset_lengths.push((offset, 0));
                continue;
            }
            let path = if p.ends_with(sep) {
                &p[..p.len() - 1]
            } else {
                &p
            };
            let has_file = !file.is_empty();
            let path_contains_file = has_file && path.ends_with(&file);

            // 拆分路径并打印子路径
            for (i, c) in path.char_indices() {
                if c == sep && i > 0 {
                    rsts.push(((&path[..i]).to_string(), empty_str.clone()));
                    rows += 1;
                }
            }

            if !has_file {
                rsts.push((path.to_string(), empty_str.clone()));
                rows += 1;
            } else {
                if path_contains_file {
                    rsts.push((path.to_string(), file));
                    rows += 1;
                } else{
                    rsts.push((path.to_string(), empty_str.clone()));
                    rows += 1;
                    // 输出path + file
                    rsts.push((format!("{}{}{}", path, sep, file), file));
                    rows += 1;
                }
            }
            offset_lengths.push((offset, rows - offset));
            //println!("{}-{}-{}-{}", len, i, offset, rows);
            offset = rows;
            i += 1;
        }
        let ele_len = rsts.len();
        let mut output = output.list_vector();
        let mut out_struct = output.struct_child(ele_len);
        let mut out_path = out_struct.child(0, ele_len);
        let mut out_file = out_struct.child(1, ele_len);
        for (index, (path, file)) in rsts.iter().enumerate() {
            out_path.insert(index, path);
            out_file.insert(index, file);
        }
        for (index, (offset, length)) in offset_lengths.iter().enumerate() {
            //println!("{}-{}-{}-{}", len, i, *offset, *length);
            output.set_entry(index, *offset, *length);
        }
        output.set_len(len);
        Ok(())
    }

    fn signatures() -> Vec<ScalarFunctionSignature> {
        vec![ScalarFunctionSignature::exact(
            vec![
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
            ],
            LogicalTypeHandle::list(&LogicalTypeHandle::struct_type(&vec![
                ("path", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
                ("file", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
            ])),
        )]
    }

}

struct PathFileUnrollToArray2;

impl VScalar for PathFileUnrollToArray2 {
    type State = ();

    unsafe fn invoke(_: &Self::State, input: &mut DataChunkHandle, output: &mut dyn WritableVector) -> Result<(), Box<dyn Error>> {
        let len = input.len();
        //println!("len:{}", len);
        let mut output = output.list_vector();
        let paths = input.flat_vector(0);
        let files = input.flat_vector(1);
        let seps = input.flat_vector(2);
        let mut i: u64 = 0;
        let mut rows = 0;
        let mut offset = 0;
        let max_len = len * 5 + 1;
        let mut out_struct = output.struct_child(max_len);
        let mut out_path = out_struct.child(0, max_len);
        let mut out_file = out_struct.child(1, max_len);
        //println!("out_path.capacity:{}", out_path.capacity());
        //println!("out_file.capacity:{}", out_file.capacity());
        for ((path_ptr, file_ptr), sep_ptr) in paths.as_slice_with_len::<duckdb_string_t>(len).iter().zip(
            files.as_slice_with_len::<duckdb_string_t>(len).iter()).zip(seps.as_slice_with_len::<duckdb_string_t>(len).iter()).take(len) {
            let p = if paths.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *path_ptr }).as_str().to_string()  };
            let file = if files.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *file_ptr }).as_str().to_string()  };
            let sep = if seps.row_is_null(i) {'.'} else { DuckString::new(&mut { *sep_ptr }).as_str().chars().next().unwrap_or('.')  };
            if p.is_empty() {
                output.set_entry(i as usize, offset, 0);
                i += 1;
                continue;
            }
            if offset + 5 >= max_len {
                output.set_entry(i as usize, offset, 0);
                i += 1;
                continue;
            }
            let path = if p.ends_with(sep) {
                &p[..p.len() - 1]
            } else {
                &p
            };
            let file = file.as_str();
            let has_file = !file.is_empty();
            let path_contains_file = has_file && path.ends_with(file);

            // 拆分路径并打印子路径
            for (i, c) in path.char_indices() {
                if c == sep && i > 0 {
                    out_path.insert(rows, &path[..i]);
                    out_file.set_null(rows);
                    rows += 1;
                }
            }

            if !has_file {
                out_path.insert(rows, path);
                out_file.set_null(rows);
                rows += 1;
            } else {
                if path_contains_file {
                    out_path.insert(rows, path);
                    out_file.insert(rows, file);
                    rows += 1;
                } else{
                    out_path.insert(rows, path);
                    out_file.set_null(rows);
                    rows += 1;
                    // 输出path + file
                    out_path.insert(rows, format!("{}{}{}", path, sep, file).as_str());
                    out_file.insert(rows, file);
                    rows += 1;
                }
            }
            output.set_entry(i as usize, offset, rows - offset);
            //println!("{}-{}-{}-{}", len, i, offset, rows);
            offset = rows;
            i += 1;
        }
        output.set_len(len);
        Ok(())
    }

    fn signatures() -> Vec<ScalarFunctionSignature> {
        vec![ScalarFunctionSignature::exact(
            vec![
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
            ],
            LogicalTypeHandle::list(&LogicalTypeHandle::struct_type(&vec![
                ("path", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
                ("file", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
            ])),
        )]
    }

}

struct PathFileUnrollToArray3;

fn reserve_capacity(capacity: usize, max_len: &mut usize,  add_len: usize,
                    output: & ListVector, out_struct: &mut StructVector, out_path:  &mut FlatVector, out_file: &mut FlatVector) {
    if capacity  >= *max_len {
        *max_len += add_len;
        *out_struct = output.struct_child(*max_len);
        *out_path = out_struct.child(0, *max_len);
        *out_file = out_struct.child(1, *max_len);
    }
}

impl VScalar for PathFileUnrollToArray3 {
    type State = ();

    unsafe fn invoke(_: &Self::State, input: &mut DataChunkHandle, output: &mut dyn WritableVector) -> Result<(), Box<dyn Error>> {
        let len = input.len();
        //println!("len:{}", len);
        let mut output = output.list_vector();
        let paths = input.flat_vector(0);
        let files = input.flat_vector(1);
        let seps = input.flat_vector(2);
        let mut i: u64 = 0;
        let mut rows = 0;
        let mut offset = 0;
        let mut max_len = len * 5;
        let add_len = len * 2;
        let mut out_struct = output.struct_child(max_len);
        let mut out_path = out_struct.child(0, max_len);
        let mut out_file = out_struct.child(1, max_len);
        //println!("out_path.capacity:{}", out_path.capacity());
        //println!("out_file.capacity:{}", out_file.capacity());
        for ((path_ptr, file_ptr), sep_ptr) in paths.as_slice_with_len::<duckdb_string_t>(len).iter().zip(
            files.as_slice_with_len::<duckdb_string_t>(len).iter()).zip(seps.as_slice_with_len::<duckdb_string_t>(len).iter()).take(len) {
            let p = if paths.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *path_ptr }).as_str().to_string()  };
            let file = if files.row_is_null(i) {"".to_string()} else { DuckString::new(&mut { *file_ptr }).as_str().to_string()  };
            let sep = if seps.row_is_null(i) {'.'} else { DuckString::new(&mut { *sep_ptr }).as_str().chars().next().unwrap_or('.')  };
            if p.is_empty() {
                output.set_entry(i as usize, offset, 0);
                i += 1;
                continue;
            }
            let path = if p.ends_with(sep) {
                &p[..p.len() - 1]
            } else {
                &p
            };
            let file = file.as_str();
            let has_file = !file.is_empty();
            let path_contains_file = has_file && path.ends_with(file);

            // 拆分路径并打印子路径
            for (i, c) in path.char_indices() {
                if c == sep && i > 0 {
                    if rows + 1 >= max_len {
                        reserve_capacity(rows + 1,& mut max_len, add_len,  &output, & mut out_struct, & mut out_path, & mut out_file);
                    }
                    out_path.insert(rows, &path[..i]);
                    out_file.set_null(rows);
                    rows += 1;
                }
            }

            if !has_file {
                if rows + 1 >= max_len {
                    reserve_capacity(rows + 1,& mut max_len, add_len,  &output, & mut out_struct, & mut out_path, & mut out_file);
                }
                out_path.insert(rows, path);
                out_file.set_null(rows);
                rows += 1;
            } else {
                if path_contains_file {
                    if rows + 1 >= max_len {
                        reserve_capacity(rows + 1,& mut max_len, add_len,  &output, & mut out_struct, & mut out_path, & mut out_file);
                    }
                    out_path.insert(rows, path);
                    out_file.insert(rows, file);
                    rows += 1;
                } else{
                    if rows + 2 >= max_len {
                        reserve_capacity(rows + 2,& mut max_len, add_len,  &output, & mut out_struct, & mut out_path, & mut out_file);
                    }
                    out_path.insert(rows, path);
                    out_file.set_null(rows);
                    rows += 1;
                    // 输出path + file
                    out_path.insert(rows, format!("{}{}{}", path, sep, file).as_str());
                    out_file.insert(rows, file);
                    rows += 1;
                }
            }
            output.set_entry(i as usize, offset, rows - offset);
            //println!("{}-{}-{}-{}", len, i, offset, rows);
            offset = rows;
            i += 1;
        }
        output.set_len(len);
        Ok(())
    }

    fn signatures() -> Vec<ScalarFunctionSignature> {
        vec![ScalarFunctionSignature::exact(
            vec![
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
                LogicalTypeHandle::from(LogicalTypeId::Varchar),
            ],
            LogicalTypeHandle::list(&LogicalTypeHandle::struct_type(&vec![
                ("path", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
                ("file", LogicalTypeHandle::from(LogicalTypeId::Varchar)),
            ])),
        )]
    }

}

pub fn register_scalar_function(conn: &Connection) -> Result<(), Box<dyn Error>> {
    conn.register_scalar_function::<StringRepeat>("u_string_repeat")?;
    conn.register_scalar_function::<StringArray>("u_string_array")?;
    conn.register_scalar_function::<PathFileUnrollToArray>("u_path_file_unroll_to_array")?;
    conn.register_scalar_function::<PathFileUnrollToArray2>("u_path_file_unroll_to_array2")?;
    conn.register_scalar_function::<PathFileUnrollToArray3>("u_path_file_unroll_to_array3")?;
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use std::error::Error;
    //use duckdb::{arrow, Connection};


    #[test]
    fn test_repeat_scalar() -> Result<(), Box<dyn Error>> {
        println!("test");
        /*let conn = Connection::open_in_memory()?;
        conn.register_scalar_function::<StringRepeat>("string_repeat")?;

        let mut stmt = conn.prepare("select string_repeat('a', n::int) as message from range(5) t(n)")?;
        let rows = stmt.query_map([], |row| {
                let v: String = row.get(0)?;
                Ok(v)
            })?;
        for row in rows {
            println!("{}", row?);
        }*/
        Ok(())
    }

}