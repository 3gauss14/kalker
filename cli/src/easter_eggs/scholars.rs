pub(super) const RAMANUJAN: &str = "Hardy thought his taxi number, 1729, was dull.
Ramanujan pointed out that it is the smallest positive
integer expressible as a sum of two positive cubes
in two different ways.

1729 = 1^3 + 12^3 = 9^3 + 10^3";

// A 32-dot diameter raster on a 2-by-4 Braille grid compensates for tall
// terminal character cells. Draw the axes in the same grid so they do not
// erase the perimeter at the intersections.
pub(super) const EULER: &str = "Euler's identity

              Im
              ⠠⢚⠢
             ⢀⣀⣐⣀⣀
          ⣠⠖⢋⠉⠁⢐ ⠉⠉⠓⢦⡀
        ⢠⠞⠁⠐⢗⠒⠂⢐     ⠙⢦
       ⢀⡏      ⢐      ⠈⣇
   ⢀⢀⢀⢀⣸⣁⢀⢀⢀⢀⢀⢀⢐⢀⢀⢀⢀⢀⢀⢀⣹⣀⢀⢀⢀⢀⢐⠤⡀  Re
     -1⢸⡄      ⢐       ⣼ 1   ⠐⠉
        ⢧      ⢐      ⢠⠇
        ⠈⠳⣄    ⢐    ⢀⡴⠋
          ⠈⠓⠦⢤⣄⣐⣀⣤⠤⠖⠋
               ⠐

Counterclockwise across the upper half: 1 -> -1.
exp(i*pi) + 1 = 0";

#[cfg(test)]
mod tests {
    use super::EULER;

    #[test]
    fn euler_diagram_contains_the_whole_unit_circle() {
        let grid: Vec<Vec<char>> = EULER
            .lines()
            .skip(3)
            .take(11)
            .map(|line| line.chars().collect())
            .collect();
        let gray = [[0, 3], [1, 4], [2, 5], [6, 7]];
        for y in 0i32..44 {
            for x in 0i32..66 {
                // Every raster dot within 0.72 dots of the perimeter must
                // survive, including where the axes cross the circle.
                let distance_squared = (x - 31).pow(2) + (y - 23).pow(2);
                if (234..=279).contains(&distance_squared) {
                    let cell = grid[y as usize / 4][x as usize / 2] as u32;
                    let shift = gray[y as usize % 4][x as usize % 2];
                    assert!(
                        (0x2800..=0x28ff).contains(&cell) && ((cell - 0x2800) & (1 << shift)) != 0,
                        "missing circle dot at ({}, {})",
                        x,
                        y
                    );
                }
            }
        }
        assert!(EULER.ends_with("exp(i*pi) + 1 = 0"));
        assert!(EULER.lines().all(|line| line.chars().count() <= 60));
    }
}
