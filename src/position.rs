use std::{env, fs, io, path::PathBuf};

pub const SIZE: i32 = 4;
pub type Point = [i32; 2];
// 内部单位是半个物理像素，沿用原版向右、向下各半像素的补偿。
pub const DEFAULT_OFFSET: Point = [1, 1];

fn path() -> io::Result<PathBuf> {
    let root = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "缺少 LOCALAPPDATA"))?;
    Ok(PathBuf::from(root).join("ele-red").join("offset.json"))
}

pub fn load() -> io::Result<Point> {
    let data = match fs::read(path()?) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(DEFAULT_OFFSET),
        other => other?,
    };
    let pixels = serde_json::from_slice::<[f64; 2]>(&data)?;
    Ok(pixels.map(|v| (v * 2.0).round() as i32))
}

pub fn save(offset: Point) -> io::Result<()> {
    let file = path()?;
    fs::create_dir_all(file.parent().unwrap())?;
    // 延用 2.0 的物理像素格式。先在同一目录写完整文件，避免覆盖时截断旧配置。
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let data = serde_json::to_vec(&offset.map(|v| v as f64 / 2.0))?;
    fs::write(&tmp, data)?;
    fs::rename(&tmp, file).inspect_err(|_| {
        let _ = fs::remove_file(tmp);
    })
}

// 仅在用户主动移动时限制偏移。分辨率临时缩小时不改写用户的校准值。
pub fn shifted(screen: Point, offset: Point, delta: Point) -> Point {
    std::array::from_fn(|i| {
        let limit = (screen[i] - SIZE).max(0);
        let current = offset[i].clamp(-limit, limit);
        current.saturating_add(delta[i]).clamp(-limit, limit)
    })
}

// 坐标及偏移以半像素为单位计算，落在半格时需要多一列或一行来分配亮度。
pub struct Dot {
    pub origin: Point,
    pub size: Point,
}

pub fn locate(screen: Point, offset: Point) -> Dot {
    let start: Point = std::array::from_fn(|i| {
        let room = (screen[i] - SIZE).max(0);
        room.saturating_add(offset[i])
            .clamp(0, room.saturating_mul(2))
    });
    Dot {
        origin: start.map(|v| v / 2),
        size: start.map(|v| SIZE + v % 2),
    }
}

impl Dot {
    // 对原来的 4×4 圆点做半像素平移。相邻像素平分覆盖率，保留左右、上下对称性。
    pub fn alpha(&self, x: i32, y: i32) -> u32 {
        let [w, h] = self.size;
        let mut count = 0;
        for dy in 0..=h - SIZE {
            for dx in 0..=w - SIZE {
                let u = 2 * (x - dx) + 1 - SIZE;
                let v = 2 * (y - dy) + 1 - SIZE;
                if u * u + v * v <= SIZE * SIZE {
                    count += 1;
                }
            }
        }
        let samples = (w - SIZE + 1) * (h - SIZE + 1);
        ((255 * count + samples / 2) / samples) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_and_offset() {
        let dot = locate([1920, 1080], DEFAULT_OFFSET);
        assert_eq!(dot.origin, [958, 538]);
        assert_eq!(dot.size, [5, 5]);
        assert_eq!(locate([1920, 1080], [0, 0]).origin, [958, 538]);
        assert_eq!(locate([2560, 1440], [-6, 8]).origin, [1275, 722]);
    }
    #[test]
    fn brightness_center_matches_target() {
        for width in [1280, 1365, 1920, 2560, 3840] {
            for height in [719, 720, 1080, 1440, 2160] {
                for dx in -3..=3 {
                    for dy in -3..=3 {
                        let dot = locate([width, height], [dx, dy]);
                        let [left, top] = dot.origin;
                        let [w, h] = dot.size;
                        let (mut sum, mut sx, mut sy) = (0, 0, 0);
                        for y in 0..h {
                            for x in 0..w {
                                let a = dot.alpha(x, y) as i32;
                                sum += a;
                                sx += a * (2 * (left + x) + 1);
                                sy += a * (2 * (top + y) + 1);
                            }
                        }
                        assert!(sum > 0);
                        assert_eq!([sx, sy], [(width + dx) * sum, (height + dy) * sum]);
                    }
                }
            }
        }
    }
    #[test]
    fn calibration_follows_resolution_without_adding_default_twice() {
        let offset = shifted([1920, 1080], DEFAULT_OFFSET, [8, -2]);
        assert_eq!(offset, [9, -1]);
        for screen in [[1920, 1080], [1280, 720], [1365, 719]] {
            let dot = locate(screen, offset);
            for (i, side) in screen.into_iter().enumerate() {
                assert_eq!(dot.origin[i] * 2 + dot.size[i] - side, offset[i]);
            }
        }
        assert_eq!(
            shifted([1280, 720], [i32::MAX, i32::MIN], [-1, 1]),
            [1275, -715]
        );
    }
    #[test]
    fn stays_visible() {
        assert_eq!(locate([1920, 1080], [i32::MIN, i32::MAX]).origin, [0, 1076]);
        assert_eq!(locate([1, 1], [3, 3]).origin, [0, 0]);
    }
}
