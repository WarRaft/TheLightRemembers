use macroquad::prelude::*;
use tlr_sim::{Hex, Terrain, Tile, World, world};

const TICK: f32 = 1.0 / world::TICKS_PER_SECOND as f32;
const DARKNESS: Color = Color::new(0.012, 0.012, 0.022, 1.0);
const FLAME: Color = Color::new(1.0, 0.72, 0.30, 1.0);

struct Camera {
    center: Vec2,
    /// Радиус гекса в пикселях.
    zoom: f32,
}

impl Camera {
    fn to_screen(&self, (x, y): (f32, f32)) -> Vec2 {
        (vec2(x, y) - self.center) * self.zoom + screen_center()
    }

    fn to_plane(&self, p: Vec2) -> Vec2 {
        (p - screen_center()) / self.zoom + self.center
    }
}

fn screen_center() -> Vec2 {
    vec2(screen_width(), screen_height()) / 2.0
}

fn mouse() -> Vec2 {
    mouse_position().into()
}

fn window_conf() -> Conf {
    Conf {
        window_title: "The Light Remembers".into(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut world = World::new(macroquad::miniquad::date::now() as u64);
    let mut camera = Camera { center: Vec2::ZERO, zoom: 26.0 };
    let mut walker_at = Vec2::from(world.walker().pos.to_plane());
    let mut follow = true;
    let mut paused = false;
    let mut debt = 0.0;

    loop {
        let dt = get_frame_time().min(0.1);

        // --- ввод ---
        let pan = vec2(
            axis(KeyCode::A, KeyCode::Left, KeyCode::D, KeyCode::Right),
            axis(KeyCode::W, KeyCode::Up, KeyCode::S, KeyCode::Down),
        );
        if pan != Vec2::ZERO {
            follow = false;
            camera.center += pan * 700.0 / camera.zoom * dt;
        }
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            let anchor = camera.to_plane(mouse());
            camera.zoom = (camera.zoom * (wheel.signum() * 0.08).exp()).clamp(6.0, 80.0);
            camera.center += anchor - camera.to_plane(mouse());
        }
        let p = camera.to_plane(mouse());
        let hovered = Hex::from_plane(p.x, p.y);
        if is_mouse_button_pressed(MouseButton::Left) {
            world.send_walker(hovered);
        }
        if is_mouse_button_pressed(MouseButton::Right) {
            world.toggle_lantern(hovered);
        }
        if is_key_pressed(KeyCode::F) {
            world.toggle_torch();
        }
        if is_key_pressed(KeyCode::C) {
            follow = true;
        }
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }

        // --- симуляция с фиксированным шагом ---
        if !paused {
            debt += dt;
            while debt >= TICK {
                world.tick();
                debt -= TICK;
            }
        }

        // --- картинка ---
        let target = Vec2::from(world.walker().pos.to_plane());
        walker_at = walker_at.lerp(target, 1.0 - (-12.0 * dt).exp());
        if follow {
            camera.center = camera.center.lerp(walker_at, 1.0 - (-5.0 * dt).exp());
        }
        draw(&world, &camera, walker_at, hovered, paused);
        next_frame().await
    }
}

fn axis(neg: KeyCode, neg_alt: KeyCode, pos: KeyCode, pos_alt: KeyCode) -> f32 {
    let down = |a, b| (is_key_down(a) || is_key_down(b)) as i32 as f32;
    down(pos, pos_alt) - down(neg, neg_alt)
}

fn draw(world: &World, camera: &Camera, walker_at: Vec2, hovered: Hex, paused: bool) {
    clear_background(DARKNESS);
    let z = camera.zoom;
    let flicker = 0.96 + 0.04 * (get_time() as f32 * 7.0).sin();

    for (hex, tile) in world.tiles() {
        let at = camera.to_screen(hex.to_plane());
        if at.x < -z || at.y < -z || at.x > screen_width() + z || at.y > screen_height() + z {
            continue;
        }
        let shade = |c: Color| shade(c, world, hex, tile, flicker);
        draw_poly(at.x, at.y, 6, z * 0.97, 30.0, shade(ground(tile)));
        match tile.terrain {
            Terrain::Tree => {
                draw_circle(at.x, at.y, z * 0.55, shade(Color::new(0.10, 0.33, 0.16, 1.0)));
                draw_circle(at.x, at.y - z * 0.12, z * 0.32, shade(Color::new(0.17, 0.46, 0.22, 1.0)));
            }
            Terrain::Rock => {
                draw_poly(at.x, at.y - z * 0.1, 6, z * 0.68, 30.0, shade(Color::new(0.56, 0.55, 0.58, 1.0)));
            }
            _ => {}
        }
    }

    for lantern in world.lanterns() {
        let at = camera.to_screen(lantern.to_plane());
        draw_circle(at.x, at.y, z * 0.28, FLAME);
        draw_circle(at.x, at.y, z * 0.14, WHITE);
    }
    let fire = camera.to_screen(Hex::ORIGIN.to_plane());
    draw_circle(fire.x, fire.y, z * 0.62 * flicker, Color::new(0.90, 0.33, 0.10, 1.0));
    draw_circle(fire.x, fire.y, z * 0.40 * flicker, FLAME);
    draw_circle(fire.x, fire.y, z * 0.18, WHITE);

    if let Some(goal) = world.walker().goal {
        let at = camera.to_screen(goal.to_plane());
        draw_circle_lines(at.x, at.y, z * 0.3, 2.0, FLAME);
    }
    let at = camera.to_screen(hovered.to_plane());
    draw_poly_lines(at.x, at.y, 6, z * 0.97, 30.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.35));

    let at = camera.to_screen(walker_at.into());
    draw_circle(at.x, at.y, z * 0.36, Color::new(0.08, 0.07, 0.10, 1.0));
    draw_circle(at.x, at.y, z * 0.29, Color::new(0.93, 0.86, 0.76, 1.0));
    if world.walker().torch {
        draw_circle(at.x + z * 0.35, at.y - z * 0.3, z * 0.16 * flicker, FLAME);
    }

    // Встроенный шрифт macroquad не знает кириллицы, поэтому HUD пока английский.
    let status = format!(
        "lit {}   remembered {}   torch {}{}",
        world.lit_count(),
        world.known_count() - world.lit_count(),
        if world.walker().torch { "on" } else { "off" },
        if paused { "   PAUSED" } else { "" },
    );
    draw_text(&status, 16.0, 28.0, 24.0, FLAME);
    draw_text(
        "LMB walk   RMB lantern   F torch   WASD pan   wheel zoom   C follow   Space pause",
        16.0,
        screen_height() - 16.0,
        20.0,
        GRAY,
    );
}

fn ground(tile: &Tile) -> Color {
    match tile.terrain {
        Terrain::Grass | Terrain::Tree => {
            let t = tile.growth as f32 / world::GROWTH_MAX as f32;
            Color::new(0.42 - 0.20 * t, 0.46 + 0.08 * t, 0.24 - 0.04 * t, 1.0)
        }
        Terrain::Dirt => Color::new(0.45, 0.35, 0.25, 1.0),
        Terrain::Rock => Color::new(0.34, 0.33, 0.37, 1.0),
        Terrain::Water => Color::new(0.15, 0.32, 0.50, 1.0),
    }
}

/// На свету — тёплый цвет по яркости, во тьме — серое воспоминание, тающее до нуля.
fn shade(c: Color, world: &World, hex: Hex, tile: &Tile, flicker: f32) -> Color {
    match tile.dark_since {
        None => {
            let l = (0.30 + 0.85 * world.light(hex)) * flicker;
            Color::new(c.r * l * 1.1, c.g * l, c.b * l * 0.9, 1.0)
        }
        Some(since) => {
            // Смешиваем с фоном сами: прозрачный кадр разные платформы показывают по-разному.
            let left = 1.0 - (world.now() - since) as f32 / world::MEMORY_TICKS as f32;
            let grey = (c.r + c.g + c.b) / 3.0 * 0.30;
            let mix = |memory: f32, dark: f32| dark + (memory - dark) * left.clamp(0.0, 1.0);
            Color::new(
                mix(grey * 0.85, DARKNESS.r),
                mix(grey * 0.9, DARKNESS.g),
                mix(grey * 1.2, DARKNESS.b),
                1.0,
            )
        }
    }
}
