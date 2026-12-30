// На Windows игра открывается без окна консоли; в отладочной сборке оно нужно.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod beast;
mod figure;
mod furrow;
mod hint;
mod hud;
mod melt;
mod pen;
mod produce;
mod rooter;
mod side;
mod soil;
mod sound;
mod tree;
mod view;
mod window;

use hud::{Command, Hud};
use macroquad::prelude::*;
use tlr_sim::{Chore, Hex, World, world};
use view::{Camera, Seal, View};

const TICK: f32 = 1.0 / world::TICKS_PER_SECOND as f32;

fn window_conf() -> Conf {
    Conf {
        window_title: "The Light Remembers".into(),
        window_width: window::SIZE.0,
        window_height: window::SIZE.1,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

fn new_world() -> World {
    World::new(macroquad::miniquad::date::now() as u64)
}

#[macroquad::main(window_conf)]
async fn main() {
    window::fit();
    let mut world = new_world();
    let mut view = View::new();
    let mut hud = Hud::new();
    let seal = Seal::new();
    let mut band = sound::Band::new();
    let mut camera = Camera { center: Vec2::ZERO, zoom: 62.0 };
    let mut selected: Option<u32> = None;
    let mut follow = false;
    let mut speed = 1;
    let mut resume_speed = 1;
    let mut debt = 0.0;
    let mut grabbed: Option<Vec2> = None;

    loop {
        let dt = get_frame_time().min(0.1);
        let mouse = Vec2::from(mouse_position());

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
            let anchor = camera.to_plane(mouse);
            camera.zoom = (camera.zoom * (wheel.signum() * 0.08).exp()).clamp(16.0, 150.0);
            camera.center += anchor - camera.to_plane(mouse);
        }
        // Нажатое колесо тащит карту: место, за которое взялись, остаётся под курсором.
        if is_mouse_button_pressed(MouseButton::Middle) && !hud.covers(mouse) {
            (grabbed, follow) = (Some(mouse), false);
        }
        if let Some(last) = grabbed.filter(|_| is_mouse_button_down(MouseButton::Middle)) {
            camera.center += camera.to_plane(last) - camera.to_plane(mouse);
            grabbed = Some(mouse);
        } else {
            grabbed = None;
        }
        let pointed = camera.to_plane(mouse);
        let hovered = Hex::from_plane(pointed.x, pointed.y);
        let on_world = !hud.covers(mouse);
        if on_world && is_mouse_button_pressed(MouseButton::Left) {
            selected = world
                .settlers()
                .iter()
                // Целятся в фигурку, а она стоит выше своей точки на земле.
                .map(|s| (s.id, (view.body(s) - vec2(0.0, 0.7)).distance(pointed)))
                .filter(|&(_, d)| d < 0.8)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id);
            follow = selected.is_some();
        }
        if on_world && is_mouse_button_pressed(MouseButton::Right) {
            // Дух берёт дар, зовёт выбранного человека, а если никто не выбран — просит свет для всех.
            let person = selected.filter(|&id| world.person(id).is_some());
            if world.accept(hovered) {
                view.ripple(hovered);
            } else if let Some(id) = person {
                world.beckon(id, hovered);
                view.ripple(hovered);
            } else {
                world.toggle_site(hovered);
            }
        }
        for (key, chore) in [(KeyCode::Q, Chore::Dig), (KeyCode::E, Chore::Fill)] {
            if on_world && is_key_pressed(key) {
                world.toggle_chore(hovered, chore);
            }
        }
        for (key, value) in [(KeyCode::Key1, 1), (KeyCode::Key2, 3), (KeyCode::Key3, 10)] {
            if is_key_pressed(key) {
                speed = value;
            }
        }
        if is_key_pressed(KeyCode::Space) {
            if speed == 0 {
                speed = resume_speed;
            } else {
                resume_speed = speed;
                speed = 0;
            }
        }
        if is_key_pressed(KeyCode::M) {
            hud.sound = !hud.sound;
        }
        if is_key_pressed(KeyCode::C) {
            follow = false;
            camera.center = Vec2::ZERO;
        }
        if is_key_pressed(KeyCode::R) && world.settlers().is_empty() {
            world = new_world();
            view = View::new();
            camera.center = Vec2::ZERO;
        }

        // --- симуляция с фиксированным шагом ---
        debt += dt * speed as f32;
        while debt >= TICK {
            world.tick();
            debt -= TICK;
        }

        // --- картинка ---
        view.update(&mut world, dt, speed as f32);
        let person = world.settlers().iter().find(|s| Some(s.id) == selected);
        if let Some(s) = person.filter(|_| follow) {
            camera.center = camera.center.lerp(view.body(s), 1.0 - (-4.0 * dt).exp());
        }
        view.draw(&world, &camera, hovered, selected);
        match hud.draw(&mut world, &view, &camera, selected, speed) {
            Some(Command::Select(id)) => {
                selected = Some(id);
                follow = true;
            }
            Some(Command::Speed(value)) => speed = value,
            None => {}
        }
        seal.draw();
        // Стук слышен тем лучше, чем ближе к нему камера.
        let near = |s: &tlr_sim::Settler| {
            let away = (view.body(s) - camera.center).length();
            let wide = screen_width() / camera.zoom;
            (1.15 - away / wide).clamp(0.0, 1.0) * (camera.zoom / 62.0).sqrt().clamp(0.4, 1.0)
        };
        match hud.sound {
            true => band.play(&world, speed, near).await,
            false => band.hush(),
        }
        let near = |hex: tlr_sim::Hex| {
            let away = (Vec2::from(hex.to_plane()) - camera.center).length();
            (1.15 - away * camera.zoom / screen_width()).clamp(0.0, 1.0)
        };
        band.jingle(&world, hud.sound && speed > 0, near).await;
        next_frame().await
    }
}

fn axis(neg: KeyCode, neg_alt: KeyCode, pos: KeyCode, pos_alt: KeyCode) -> f32 {
    let down = |a, b| (is_key_down(a) || is_key_down(b)) as i32 as f32;
    down(pos, pos_alt) - down(neg, neg_alt)
}
