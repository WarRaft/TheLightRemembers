//! Таяние во тьме: сперва гаснет цвет, потом пропадает тень под ногами, рвётся тело, последними гаснут глаза.
//! У огня всё возвращается в обратном порядке.

use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use macroquad::prelude::*;
use tlr_sim::Settler;
use tlr_sim::settler::FEAR_MAX;

use crate::pen::Pen;

/// Что ещё осталось от человека. Стадии перекрываются, но начинаются и кончаются строго по очереди.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Melt {
    /// Сколько от человека уже взяла тьма.
    pub gone: f32,
    /// 1 — живые краски, 0 — серый.
    pub color: f32,
    /// 1 — тень под ногами на месте.
    pub shadow: f32,
    /// 0 — тело цело, 1 — от него ничего не осталось.
    pub torn: f32,
    /// 1 — глаза видны.
    pub eyes: f32,
}

impl Melt {
    pub fn of(s: &Settler) -> Self {
        Self::at((s.fear as f32 / FEAR_MAX as f32).clamp(0.0, 1.0))
    }

    pub fn at(gone: f32) -> Self {
        let past = |from: f32, to: f32| ((gone - from) / (to - from)).clamp(0.0, 1.0);
        Self {
            gone,
            color: 1.0 - past(0.0, 0.40),
            shadow: 1.0 - past(0.25, 0.50),
            torn: past(0.40, 0.90),
            eyes: 1.0 - past(0.90, 1.0),
        }
    }
}

/// Рвёт всё, что нарисовано между `begin` и `end`: дыры сквозные, сколько бы слоёв ни было у рисунка.
pub struct Tear(Option<Material>);

impl Tear {
    pub fn new() -> Self {
        let alpha = BlendState::new(
            Equation::Add,
            BlendFactor::Value(BlendValue::SourceAlpha),
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        );
        let params = MaterialParams {
            pipeline_params: PipelineParams { color_blend: Some(alpha), ..Default::default() },
            uniforms: vec![
                UniformDesc::new("Place", UniformType::Float4),
                UniformDesc::new("Core", UniformType::Float2),
                UniformDesc::new("Torn", UniformType::Float2),
            ],
            ..Default::default()
        };
        let made = load_material(ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT }, params);
        // Без шейдера играть можно: человек останется просто серым.
        Self(
            made.inspect_err(|e| {
                error!("Таяние не нарисовать: {:?}", e);
            })
            .ok(),
        )
    }

    /// `core` — что держится дольше всего, в координатах пера; `salt` — свой узор прорех у каждого.
    pub fn begin(&self, pen: &Pen, core: Vec2, torn: f32, salt: f32) {
        if let Some(m) = self.0.as_ref().filter(|_| torn > 0.0) {
            m.set_uniform("Place", vec4(pen.at.x, pen.at.y, pen.scale * pen.flip, pen.scale));
            m.set_uniform("Core", core);
            m.set_uniform("Torn", vec2(torn, salt));
            gl_use_material(m);
        }
    }

    pub fn end(&self) {
        gl_use_default_material();
    }
}

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying highp vec2 at;
varying lowp vec4 color;

uniform mat4 Model;
uniform mat4 Projection;
uniform highp vec4 Place;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    at = vec2((position.x - Place.x) / Place.z, (Place.y - position.y) / Place.w);
}"#;

/// Прорехи идут от краёв к голове. Кромка прорехи тушевая.
const FRAGMENT: &str = r#"#version 100
precision highp float;

varying highp vec2 at;
varying lowp vec4 color;

uniform highp vec2 Core;
uniform highp vec2 Torn;

float hash(vec2 p) {
    p = fract(p * vec2(0.1031, 0.1130) + Torn.y);
    p += dot(p, p.yx + 33.33);
    return fract((p.x + p.y) * p.x);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}

void main() {
    vec2 p = at + 40.0;
    float grain = 0.65 * noise(p * 9.0) + 0.35 * noise(p * 21.0);
    float near = 1.0 - clamp(length(at - Core) / 1.35, 0.0, 1.0);
    float hold = 0.55 * grain + 0.45 * near;
    // Сперва редкие прорехи, под конец быстро: лицо держится почти до последнего.
    float left = hold - (0.10 + 0.90 * pow(Torn.x, 1.5));
    if (left < 0.0) discard;
    float ink = 1.0 - smoothstep(0.015, 0.05, left);
    gl_FragColor = vec4(mix(color.rgb, vec3(0.06, 0.05, 0.09), ink), color.a);
}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_goes_first_then_the_shadow_then_the_body_and_the_eyes_last() {
        assert_eq!(
            Melt::at(0.0),
            Melt { gone: 0.0, color: 1.0, shadow: 1.0, torn: 0.0, eyes: 1.0 },
            "у огня человек цел"
        );
        let steps: Vec<Melt> = (0..=100).map(|k| Melt::at(k as f32 / 100.0)).collect();
        let first = |done: fn(&Melt) -> bool| steps.iter().position(done).unwrap();
        let starts =
            [first(|m| m.color < 1.0), first(|m| m.shadow < 1.0), first(|m| m.torn > 0.0), first(|m| m.eyes < 1.0)];
        let ends =
            [first(|m| m.color == 0.0), first(|m| m.shadow == 0.0), first(|m| m.torn == 1.0), first(|m| m.eyes == 0.0)];
        assert!(starts.is_sorted_by(|a, b| a < b) && ends.is_sorted_by(|a, b| a < b), "{starts:?} {ends:?}");
        assert!(steps.iter().all(|m| m.eyes == 1.0 || m.torn == 1.0), "пока есть тело, глаза целы");
    }
}
