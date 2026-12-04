const WIDTH: usize = 60;
const HEIGHT: usize = 14;
const FRAME_COUNT: usize = 10;
type Canvas = [[u8; WIDTH]; HEIGHT];

pub(super) fn frames() -> Vec<(String, u64)> {
    (0..FRAME_COUNT)
        .map(|step| {
            let duration = if step + 1 == FRAME_COUNT { 260 } else { 115 };
            (frame(step), duration)
        })
        .collect()
}

fn frame(step: usize) -> String {
    let mut scene = [[b' '; WIDTH]; HEIGHT];
    for (x, y, glyph) in [
        (2, 1, "."),
        (16, 0, "."),
        (23, 2, "+"),
        (32, 1, "."),
        (43, 0, "."),
        (49, 2, "*"),
        (57, 0, "."),
    ] {
        put(&mut scene, x, y, glyph);
    }
    put(&mut scene, 8, 0, " _");
    put(&mut scene, 8, 1, "/ )");
    put(&mut scene, 8, 2, "\\_)");

    // Far windows drift gently; closer telephone poles pass much faster.
    let tick = step as i32;
    for offset in [-21, 0, 21, 42, 63] {
        let x = offset + 10 - tick;
        put(&mut scene, x, 6, "o  .");
        put(&mut scene, x + 7, 7, "o o");
    }
    for offset in [0, 22, 44, 66, 88, 110] {
        let x = offset + 8 - 5 * tick;
        put(&mut scene, x - 2, 4, "--+--");
        put(&mut scene, x - 2, 5, "  |");
        for y in 6..12 {
            put(&mut scene, x, y, "|");
        }
    }

    let x = -5 + 2 * tick;
    put(&mut scene, x + 31 - tick % 3, 4, ".  .");
    put(&mut scene, x + 34 - tick % 2, 5, "~  .");
    put(&mut scene, x + 36, 6, "_");
    put(&mut scene, x, 7, "  .------------------.  .----.   _[_]_");
    put(
        &mut scene,
        x,
        8,
        "  | []  vagabnd  []  |  | __ |.-'     '-.",
    );
    put(
        &mut scene,
        x,
        9,
        "  |                  |--||__||         *\\_",
    );
    put(
        &mut scene,
        x,
        10,
        " _|__________________|  |____|_____________\\",
    );
    put(
        &mut scene,
        x,
        11,
        if step % 2 == 0 {
            "   (o)            (o)     (O)====(O)   (o)"
        } else {
            "   (o)            (o)     (@)----(@)   (o)"
        },
    );

    scene[12].fill(b'=');
    for column in 0..WIDTH {
        if (column + 2 * step) % 6 < 4 {
            scene[13][column] = b'-';
        }
    }

    scene
        .iter()
        .map(|row| std::str::from_utf8(row).expect("ASCII canvas").trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

// Clip to the panel, including while the rear of the train enters from the left.
fn put(canvas: &mut Canvas, x: i32, y: usize, glyphs: &str) {
    for (index, glyph) in glyphs.bytes().enumerate() {
        let col = x + index as i32;
        if (0..WIDTH as i32).contains(&col) {
            canvas[y][col as usize] = glyph;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn train_frames_are_fixed_height_and_fit_the_terminal() {
        let frames = frames();
        let duration: u64 = frames.iter().map(|(_, time)| time).sum();
        assert!((1_000..=1_500).contains(&duration));

        for (frame, time) in &frames {
            assert!(frame.is_ascii());
            assert!(!frame.ends_with('\n'));
            assert_eq!(frame.lines().count(), HEIGHT);
            assert!(frame.lines().all(|line| line.len() <= WIDTH));
            assert!(*time > 0);
        }

        let first = &frames.first().unwrap().0;
        let last = &frames.last().unwrap().0;
        let sign_column = |frame: &str| frame.lines().nth(8).unwrap().find("vagabnd").unwrap();
        assert!(sign_column(last) > sign_column(first));
        assert_ne!(first.lines().nth(4), last.lines().nth(4));
        assert!(last.contains("(o)"));
    }
}
