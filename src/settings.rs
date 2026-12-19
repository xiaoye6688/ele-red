use crate::position::{Point, DEFAULT_OFFSET};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn path() -> io::Result<PathBuf> {
    let root = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "缺少 LOCALAPPDATA"))?;
    Ok(PathBuf::from(root).join("ele-red").join("offset.json"))
}

pub fn load() -> io::Result<Point> {
    load_from(&path()?)
}

fn load_from(file: &Path) -> io::Result<Point> {
    let data = match fs::read(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(DEFAULT_OFFSET),
        other => other?,
    };
    // 文件沿用 2.0 的物理像素格式，内存中的偏移量以半像素为单位。
    let pixels = serde_json::from_slice::<[f64; 2]>(&data)?;
    Ok(pixels.map(|v| (v * 2.0).round() as i32))
}

pub fn save(offset: Point) -> io::Result<()> {
    save_to(&path()?, offset)
}

fn save_to(file: &Path, offset: Point) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    // 在同一目录写完整文件后再替换，避免写入失败时截断旧配置。
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let data = serde_json::to_vec(&offset.map(|v| v as f64 / 2.0))?;
    fs::write(&tmp, data)?;
    fs::rename(&tmp, file).inspect_err(|_| {
        let _ = fs::remove_file(tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn settings_round_trip_and_replacement() -> io::Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let name = format!("ele-red-test-{}-{}", std::process::id(), stamp.as_nanos());
        let dir = env::temp_dir().join(name);
        fs::create_dir(&dir)?;
        let file = dir.join("offset.json");

        assert_eq!(load_from(&file)?, DEFAULT_OFFSET);
        save_to(&file, [5, -3])?;
        assert_eq!(fs::read_to_string(&file)?, "[2.5,-1.5]");
        assert_eq!(load_from(&file)?, [5, -3]);
        save_to(&file, [0, 1])?;
        assert_eq!(load_from(&file)?, [0, 1]);

        fs::write(&file, "[3,-2]")?;
        assert_eq!(load_from(&file)?, [6, -4]);
        fs::write(&file, "[3,")?;
        assert!(load_from(&file).is_err());
        fs::remove_file(file)?;
        fs::remove_dir(dir)
    }
}
