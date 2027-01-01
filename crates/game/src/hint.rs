//! Подсказки под курсором: что это такое и что об этом знают люди.
//!
//! Тайного здесь нет. Если свойство вещи ещё не открыл никто из живых, игрок его не узнает.
//! Не выдаёт подсказка и того, что здесь вообще есть что открывать.

use macroquad::prelude::*;
use tlr_sim::fruit::Place;
use tlr_sim::fruit::{Prep, State};
use tlr_sim::kiln::KILN;
use tlr_sim::lore::{Thing, Tool};
use tlr_sim::soil::{HEARTH, filling};
use tlr_sim::summons::Debt;
use tlr_sim::terrain::{DEEPEST, FORD};
use tlr_sim::{
    Ail, Beast, Blaze, Breed, Chore, Cube, Cut, Food, Fuel, Herb, Hex, Ilk, Item, Loss, Make, Matter, Mood, Ore, Piece,
    Remedy, Rooter, Settler, Shade, Smoke, Temper, Terrain, Tile, Truth, World,
};

use crate::view::View;

pub type Lines = Vec<String>;

/// Что под курсором в мире. Первая строка — название.
pub fn under(world: &World, view: &View, at: Vec2) -> Lines {
    let near = |p: Vec2| (p - vec2(0.0, 0.7)).distance(at);
    let person = world.settlers().iter().map(|s| (near(view.body(s)), s)).filter(|x| x.0 < 0.6);
    if let Some((_, s)) = person.min_by(|a, b| a.0.total_cmp(&b.0)) {
        return someone(world, s);
    }
    if let Some(s) = world.shades().iter().find(|s| !s.hidden() && near(view.shade(s)) < 0.7) {
        return shade(world, s);
    }
    let shown = |b: &&Beast| !b.hidden() && (view.beast(b) - vec2(0.0, 0.12)).distance(at) < 0.25;
    if let Some(b) = world.beasts().iter().find(shown) {
        return beast(world, b);
    }
    let big = |r: &&Rooter| (view.rooter(r) - vec2(0.0, 0.22)).distance(at) < 0.40;
    if let Some(r) = world.rooters().iter().find(big) {
        return rooter(world, r);
    }
    let hex = Hex::from_plane(at.x, at.y);
    let Some(tile) = world.tile(hex) else { return Lines::new() };
    let mut lines = standing(world, hex).unwrap_or_else(|| land(world, hex, tile));
    if let Some(gift) = world.offerings().iter().find(|o| o.hex == hex) {
        let who = world.name_of(gift.by).unwrap_or("кто-то");
        let why = if gift.why == Debt::Fear {
            "Чтобы дух не злился"
        } else {
            "В благодарность духу"
        };
        lines.push(format!("Дар духу: {}", gift.gift.label()));
        lines.push(format!("От кого: {who}"));
        lines.push(format!("{why}. Правая кнопка — принять"));
    }
    if world.sites().contains(&hex) {
        lines.push("Знак духа: нужен свет".into());
    }
    for (_, chore) in world.chores().iter().filter(|c| c.0 == hex) {
        lines.push(
            if *chore == Chore::Dig {
                "Знак духа: копать"
            } else {
                "Знак духа: замостить"
            }
            .into(),
        );
    }
    if world.sites().contains(&hex) || world.chores().iter().any(|c| c.0 == hex) {
        for omen in world.omens(hex) {
            lines.push(format!("{}: знак {}", omen.by, if omen.good { "добрый" } else { "дурной" }));
            lines.extend((!omen.against.is_empty()).then(|| format!("Спорят: {}", omen.against.join(", "))));
        }
        let [yes, no, ask] = world.opinions(hex);
        if yes.is_empty() && no.is_empty() && ask.is_empty() {
            lines.push("Пока никто не заметил".into());
        }
        lines.extend((!yes.is_empty()).then(|| format!("Согласны: {}", yes.join(", "))));
        lines.extend((!ask.is_empty()).then(|| format!("Хотят спросить знахаря: {}", ask.join(", "))));
        lines.extend((!no.is_empty()).then(|| format!("Не хотят: {}", no.join(", "))));
    }
    if tile.dark_since.is_some() {
        lines.push("Место во тьме: скоро она его забудет".into());
    }
    lines
}

pub fn someone(world: &World, s: &Settler) -> Lines {
    let mut lines = vec![s.name.into()];
    lines.extend(s.revered.then(|| "Толкует волю духа".into()));
    lines.extend(s.heals.then(|| "Лечит людей".into()));
    lines.push(s.dabbling().map_or(format!("Хочет {}", s.goal.label()), |p| format!("Любит {}", p.idling())));
    if let Some(a) = s.plan.front() {
        lines.push(format!("Сейчас: {} — {}", a.verb(), a.object(world)));
    }
    if let Some((item, n)) = s.carry {
        lines.push(format!("В руках: {} ×{n}", item.label()));
    }
    if let Some(m) = s.moodlets.iter().max_by(|a, b| a.value.abs().total_cmp(&b.value.abs())) {
        lines.push(format!("На душе: {} ({:+.0})", m.label, m.value));
    }
    let woes = [
        (s.hunger > 70.0, "Голод"),
        (s.fatigue > 75.0, "Усталость"),
        (s.chill > 60.0, "Холод"),
        (s.health < 50.0, "Плохое здоровье"),
        (s.wound.is_some_and(|w| !w.sore()), "Рана на руке"),
        (s.wound.is_some_and(|w| w.sore()), "Рана на руке покраснела и горит"),
        (s.ringed(), "Красное кольцо на руке, чешется"),
        (s.fear > 0 && !world.is_safe(s.pos), "Тает во тьме"),
        (s.torch > 0 && s.torch < 150, if s.lamp.is_some() { "Масло на исходе" } else { "Факел догорает" }),
    ];
    lines.extend(woes.into_iter().filter(|w| w.0).map(|w| w.1.into()));
    lines
}

fn shade(world: &World, s: &Shade) -> Lines {
    let (name, does) = match s.ilk {
        Ilk::Snuffer => ("Гасящая тень", "Задувает огонь"),
        Ilk::Snatcher => ("Хватающая тень", "Тащит во тьму тех, кто остался без света"),
    };
    let might = match s.might {
        m if m > 1.15 => "Крупная и сильная",
        m if m < 0.85 => "Мелкая и слабая",
        _ => "Обычной силы",
    };
    let mut lines: Lines = vec![name.into(), does.into(), might.into()];
    if s.melt > 0.0 {
        lines.push("Тает на свету".into());
    } else if knows(world, Truth::LightMelts) {
        lines.push("Свет её убивает, удар только отгоняет".into());
    }
    lines
}

/// То, что стоит на гексе.
/// Зверёк: что он делает, видно, а кто он такой, знают, только если его уже видели.
fn beast(world: &World, b: &Beast) -> Lines {
    let name = match () {
        _ if world.beast_named() => "Щекан",
        _ if world.beast_met() => "Зверёк",
        _ => "Кто-то маленький",
    };
    let deed = match b.mood {
        Mood::Alert => "Замер и слушает",
        Mood::Flees => "Удирает в нору",
        Mood::Hides => "Выглядывает из норы",
        Mood::Eats => "Ест",
        Mood::Digs => "Роет землю",
        _ if b.cheeks.is_some() => "Щёки набиты",
        _ => "Бегает по своим делам",
    };
    let new = (!world.beast_met()).then_some("Люди его ещё не видели");
    let mut lines: Lines = [Some(name), Some(deed), new].into_iter().flatten().map(String::from).collect();
    let names = |fits: &dyn Fn(u32) -> bool| {
        world.settlers().iter().filter(|s| fits(s.id)).map(|s| s.name).collect::<Vec<_>>().join(", ")
    };
    let ties = [("Ест с руки", names(&|id| b.tame_to(id))), ("Обходит стороной", names(&|id| b.shuns(id)))];
    lines.extend(ties.into_iter().filter(|t| !t.1.is_empty()).map(|(what, who)| format!("{what}: {who}")));
    let learnt = [Truth::BeastSenses, Truth::BeastHoards, Truth::BeastTastes, Truth::BeastOwnGut, Truth::BeastSteals];
    lines.extend(facts(world, &learnt));
    lines
}

/// Роюн: что он делает, видно по позе, а кто он такой, знают, только если его уже видели.
fn rooter(world: &World, r: &Rooter) -> Lines {
    let name = match () {
        _ if world.rooter_named() => "Роюн",
        _ if world.rooter_met() => "Зверь с рылом",
        _ => "Кто-то щетинистый",
    };
    let deed = match r.temper {
        Temper::Roots => "Роет землю",
        Temper::Bristles => "Щетина дыбом, рыло к земле",
        Temper::Charges => "Бросается",
        Temper::Flees => "Удирает к лёжке",
        Temper::Sleeps => "Спит в лёжке",
        Temper::Calm => "Принюхивается",
        Temper::Basks => "Подставил бок и жмурится",
    };
    let new = (!world.rooter_met()).then_some("Люди его ещё не видели");
    let mut lines: Lines = [Some(name), Some(deed), new].into_iter().flatten().map(String::from).collect();
    let names = |fits: &dyn Fn(u32) -> bool| {
        world.settlers().iter().filter(|s| fits(s.id)).map(|s| s.name).collect::<Vec<_>>().join(", ")
    };
    let ties = [
        ("Даёт почесать бок", names(&|id| r.close_to(id))),
        ("Не щетинится", names(&|id| r.trusts(id) && !r.close_to(id))),
        ("Помнит обиду", names(&|id| r.resents(id))),
    ];
    lines.extend(ties.into_iter().filter(|t| !t.1.is_empty()).map(|(what, who)| format!("{what}: {who}")));
    lines.extend(r.patchy().then(|| "На боку проплешины с красным краем".into()));
    let learnt = [
        Truth::RooterBristles,
        Truth::RooterFire,
        Truth::RooterDin,
        Truth::RooterRot,
        Truth::RooterFinds,
        Truth::BaldItches,
        Truth::RotBalds,
    ];
    lines.extend(facts(world, &learnt));
    lines
}

fn standing(world: &World, hex: Hex) -> Option<Lines> {
    if world.is_fire(hex) {
        return Some(fire(world, hex));
    }
    if let Some(lamp) = world.lamps().iter().find(|l| l.pos == hex) {
        let left = lamp.fuel / lamp.capacity();
        let (name, state) = match lamp.oil {
            true if left <= 0.0 => ("Лампа", "Масло кончилось"),
            true if left < 0.3 => ("Лампа", "Масла почти не осталось"),
            true => ("Лампа", "Горит ровно и долго"),
            false if left < 0.4 => ("Факел в земле", "Вот-вот догорит"),
            false => ("Факел в земле", "Палка горит быстро"),
        };
        return Some(vec![name.into(), state.into()]);
    }
    if let Some(kiln) = world.kiln().filter(|k| k.pos == hex) {
        let state = match () {
            _ if !kiln.done => format!("Кирпичей {} из {KILN}", kiln.bricks.len()),
            _ if kiln.lit() && world.coaled() => "Гудит на древесном угле".into(),
            _ if kiln.lit() => "Топится".into(),
            _ => "Холодная: перед делом её топят".into(),
        };
        let name = if kiln.done { "Печь" } else { "Печь ещё складывают" };
        return Some(vec![name.into(), state, "Жар в ней сильнее, чем в костре".into()]);
    }
    if world.mound().is_some_and(|m| m.pos == hex) {
        let (name, state) = match world.smoke() {
            Smoke::Bare => ("Сложенные дрова", "Их собираются укрыть землёй"),
            Smoke::White => ("Дрова под землёй", "Тлеют: валит белый дым"),
            Smoke::Blue => ("Дрова под землёй", "Дым посинел и редеет"),
            Smoke::Gone => ("Дрова под землёй", "Больше не дымит"),
        };
        return Some(vec![name.into(), state.into()]);
    }
    if world.pit().is_some_and(|p| p.pos == hex) {
        let n: u32 = world.pit_fruit().iter().map(|x| x.1).sum();
        let state = if n == 0 { "Пока пустая".into() } else { format!("Плодов внутри: {n}") };
        return Some(vec!["Прохладная яма".into(), state, "В глине холодно даже у костра".into()]);
    }
    if let Some(bell) = world.bells().find(|b| b.pos == hex) {
        let who = world.name_of(bell.by).unwrap_or("кто-то");
        let why = if knows(world, Truth::BellGuards) {
            "Зазвенит, если кто-то заденет верёвку"
        } else {
            "Повесили ради звона"
        };
        return Some(vec!["Бубенец".into(), format!("Чья работа: {who}"), why.into()]);
    }
    if let Some(f) = world.furniture_at(hex) {
        let owner = f.owner.and_then(|id| world.person(id)).map(|p| p.name);
        let name = match f.make {
            Make::Grass => "Лежанка из травы".into(),
            make => format!("{}: {}", capital(f.piece.label()), make.label()),
        };
        let whose = match owner {
            Some(name) => format!("Хозяин места: {name}"),
            None if f.piece == Piece::Table => "Общий".into(),
            None => "Ничья".into(),
        };
        let worn = match f.state {
            _ if !f.done => Some("Трава слежалась"),
            w if w < 0.35 => Some("Скоро развалится"),
            _ => None,
        };
        let lines = [Some(name), Some(whose), worn.map(String::from), pattern(world, f.paint)];
        return Some(lines.into_iter().flatten().collect());
    }
    if let Some(f) = world.grave_at(hex) {
        let peace = match (f.mourned, f.taken) {
            (_, true) => "Вещь осталась у теней",
            (false, _) => "Поминки ещё впереди",
            _ => "Свет помнит",
        };
        let song = f.song.map(|_| "Есть песня, сложенная всеми вместе".to_string());
        let lines =
            [f.name.into(), format!("Снов у огня: {}", f.sleeps), format!("Причина: {}", f.cause), peace.into()];
        let alive = world.still_sung(f.id).then(|| "Помнят и то, как пелось при жизни".to_string());
        return Some(lines.into_iter().chain(song).chain(alive).chain(pattern(world, f.paint)).collect());
    }
    let tablet = world.tablet_at(hex)?;
    let signs = tablet.signs.iter().map(|s| {
        let by = world.name_of(s.by).unwrap_or("кто-то");
        format!("{} ({by})", s.note.label())
    });
    Some(std::iter::once("Резная доска".into()).chain(signs).collect())
}

/// Чьи знаки в узоре.
fn pattern(world: &World, paint: Option<tlr_sim::Paint>) -> Option<String> {
    paint?.motif.map(|m| format!("Узор: {}", world.motif_label(&m)))
}

/// О костре говорят словами то же, что видно по пламени.
fn fire(world: &World, hex: Hex) -> Lines {
    let (name, state) = match world.blaze() {
        Blaze::Out if hex != Hex::ORIGIN => ("Костёр погас", "Скоро тьма заберёт это место"),
        Blaze::Out => ("Костёр погас", "Тьма вот-вот заберёт всё"),
        Blaze::Embers => ("Головешки", "Костёр вот-вот потухнет"),
        Blaze::Low => ("Маленький огонь", "Света хватает, а жара мало"),
        Blaze::Steady if knows(world, Truth::DryHardens) => ("Костёр", "На таком варят и обжигают"),
        Blaze::Steady => ("Костёр", "Горит ровно"),
        Blaze::High if world.sweltering() => ("Костёр раскалён добела", "В нём горючая руда"),
        Blaze::High => ("Большой огонь", "Дров лишку: они сгорают вдвое быстрее"),
    };
    let mut lines: Lines = vec![name.into(), state.into()];
    if world.yards().count() > 1 {
        let folk: Vec<_> = world.settlers().iter().filter(|s| s.hearth == hex).map(|s| s.name).collect();
        lines.push(if folk.is_empty() {
            "Здесь никто не живёт".into()
        } else {
            format!("Здесь живут: {}", folk.join(", "))
        });
    }
    match world.racks().iter().filter(|r| r.done >= 1.0).count() {
        _ if world.racks().is_empty() => {}
        0 => lines.push("На палках сохнут плоды".into()),
        _ => lines.push("На палках плоды, их пора снимать".into()),
    }
    if let Some(paint) = world.pot_paint() {
        lines.push(match paint.motif {
            Some(m) => format!("Узор на горшке: {}", world.motif_label(&m)),
            None => "На горшке отпечаток цветных пальцев".into(),
        });
        if paint.greasy {
            lines.extend(facts(world, &[Truth::OilBinds]));
        }
    }
    for tub in world.tubs().iter().filter(|t| t.load.is_some()) {
        let stuff = tub.load.and_then(|(item, _)| tlr_sim::Stuff::of(item));
        lines.push(
            match (stuff, tub.done < 1.0) {
                (None, true) => "В туеске мокнут плоды",
                (None, false) => "Плоды в туеске размокли, пора вынимать",
                (Some(tlr_sim::Stuff::Fiber), true) => "В туеске мокнет трава",
                (Some(tlr_sim::Stuff::Fiber), false) => "Трава в туеске размокла и гнётся",
                (Some(tlr_sim::Stuff::Bark), true) => "В туеске мокнет кора",
                (Some(tlr_sim::Stuff::Bark), false) => "Кора в туеске размокла и гнётся",
            }
            .into(),
        );
    }
    if world.smoky() {
        let known = knows(world, Truth::SmokeKeeps);
        lines.push(
            if known {
                "Чадит дёрн: дым гонит мух от еды"
            } else {
                "Чадит дёрн, дым ест глаза"
            }
            .into(),
        );
    }
    if let Some(ore) = world.spill() {
        lines.push(format!("Рядом застыла лужицей руда: {}", ore.label()));
    }
    if !world.hanging().is_empty() {
        let drying = !world.sheaves().is_empty();
        lines.push(
            if drying {
                "На жерди сохнет трава"
            } else {
                "На жерди висит сушёная трава"
            }
            .into(),
        );
    }
    for vat in world.vats() {
        lines.push(
            if vat.done < 1.0 {
                "В бамбуке что-то бродит"
            } else {
                "Бамбук пора открывать"
            }
            .into(),
        );
    }
    match world.hearth().len() {
        0 => {}
        HEARTH => lines.push("Обложен кирпичом и ест меньше дров".into()),
        n => lines.push(format!("Кирпичей вокруг: {n} из {HEARTH}")),
    }
    if let Some(wear) = world.crock() {
        let pot = if world.glazed() { "Горшок из печи" } else { "Горшок" };
        let age = match wear {
            w if w < 0.3 => "крепкий",
            w if w < 0.75 => "в трещинах",
            _ => "вот-вот расколется",
        };
        let water = if world.watered() { ", внутри вода" } else { "" };
        let brew = world.pot().map_or(water.into(), |k| format!(", внутри {} плод", k.label()));
        lines.push(format!("{pot}: {age}{brew}"));
        lines.extend(world.lidded().then(|| "Горшок накрывают корой".into()));
    }
    if world.boiled() > 0 {
        lines.push(format!("Кипячёной воды, кружек: {}", world.boiled()));
    }
    if world.second_crock().is_some() {
        lines.push("Второй горшок стоит без дела".into());
    }
    if let Some((wear, ..)) = world.drum() {
        let skin = match wear {
            w if w < 0.35 => "кожа тугая",
            w if w < 0.75 => "кожа вытерлась",
            _ => "кожа вот-вот лопнет",
        };
        lines.push(format!("Барабан: {skin}"));
    }
    if let Some(dry) = world.drying() {
        lines.push(
            if dry < 1.0 {
                "Рядом сохнет сырой горшок"
            } else {
                "Рядом ждёт огня сухой горшок"
            }
            .into(),
        );
    }
    lines
}

/// Сама земля и что на ней растёт.
fn land(world: &World, hex: Hex, tile: &Tile) -> Lines {
    let mut lines = match tile.terrain {
        Terrain::Rock => match tile.vein {
            Some(v) => vec![format!("Жила: {} руда", v.ore.label()), format!("Кусков: {}", v.left), ore(world, v.ore)],
            None => vec!["Скала".into(), "Звук и свет сквозь неё не проходят".into()],
        },
        Terrain::Water if tile.bridge.is_some() => {
            let bridge = tile.bridge.expect("только что проверили");
            let walk = match bridge.lift {
                None => "По нему ходят посуху",
                Some(false) => "Подъёмный: сейчас опущен, по нему ходят посуху",
                Some(true) => "Подъёмный: сейчас поднят, по нему не пройти",
            };
            vec![
                bridge.deck.label().into(),
                format!("Под ним вода, глубина: {} из {DEEPEST}", world.depth(hex).unwrap_or(0)),
                walk.into(),
            ]
        }
        Terrain::Water => match world.depth(hex) {
            Some(0) | None => vec!["Лужа".into(), format!("Чтобы засыпать, нужно кубиков: {}", filling(0))],
            Some(depth) => {
                let ford = if depth <= FORD {
                    "Видно дно: можно перейти вброд"
                } else {
                    "Вброд не перейти"
                };
                vec![
                    "Вода".into(),
                    format!("Глубина: {depth} из {DEEPEST}"),
                    ford.into(),
                    format!("Чтобы засыпать, нужно кубиков: {}", filling(depth)),
                ]
            }
        },
        Terrain::Bamboo => {
            let mut lines = vec!["Заросли бамбука".into()];
            lines.extend(facts(world, &[Truth::Yields(Tool::Flake, Thing::Bamboo)]));
            lines
        }
        Terrain::Tree if tile.crop.is_none() => wood(world, tile),
        _ => match tile.top() {
            Some(cube) => soil(world, cube),
            None => vec!["Голая плита".into(), "Глубже не выкопать".into()],
        },
    };
    if let Some(crop) = tile.crop {
        let (name, food) = match crop.place {
            Place::Under => ("Цветок".to_string(), None),
            place => {
                let on = match place {
                    Place::Tree => "на дереве",
                    Place::Bush => "на кусте",
                    _ => "на земле",
                };
                (format!("{} плод {on}", capital(&crop.kind.label())), Some(Food::raw(crop.kind)))
            }
        };
        lines = vec![name];
        // О том, что под цветком есть плод, рассказывать рано: пусть выкопают.
        if let Some(food) = food {
            lines.extend(taste(world, food));
        }
        if tile.harvest().is_none() {
            lines.push("Ещё не созрело".into());
        }
    } else if tile.young {
        lines.push("Здесь растёт росток".into());
    }
    if tile.logs > 0 {
        lines.push(format!("Лежат брёвна: {}", tile.logs));
        if tile.glows() {
            lines.push("Трухлявое бревно светится".into());
            lines.extend(facts(world, &[Truth::Foxfire]));
        }
    }
    if let Some(herb) = tile.herb() {
        lines.push(capital(herb.label()));
        lines.extend(remedy(world, herb));
    }
    if tile.pelts > 0 {
        lines.push("Лежит тёмный мех растаявшей тени".into());
    }
    if let Some(h) = world.hoards().iter().find(|h| h.pos == hex) {
        // Что зарыто, говорят, только пока это помнит хоть кто-то. Что с ним стало, увидят, раскопав.
        if h.remembered() {
            lines.push(format!("Закопано: {} ×{}", h.item.label(), h.n));
            lines.extend(facts(world, &[Truth::EarthEats, Truth::EarthSpares, Truth::EarthKeeps]));
            lines.extend(facts(world, &[Truth::EarthGlows, Truth::BarkLasts]));
            if h.lined() {
                lines.push("Ямка выстлана корой".into());
            }
        } else if world.loose_soil(h) > 0.0 {
            lines.push("Земля рыхлая: здесь копали".into());
        }
    }
    if world.hoards().iter().any(|h| h.pos == hex && h.glowing() > 0.3) {
        lines.push("Земля светится".into());
    }
    if world.lined_at(hex) {
        lines.push("Пустая ямка, выстланная корой".into());
        lines.extend(facts(world, &[Truth::BarkLasts]));
    }
    if world.dens().iter().any(|d| d.pos == hex) {
        lines.push(if world.beast_named() { "Нора щекана" } else { "Чья-то нора" }.into());
    }
    if world.caches().iter().any(|c| c.pos == hex && world.loose_cache(c) > 0.0) {
        lines.push("Бугорок свежей земли: рыли маленькими лапами".into());
    }
    if world.rooters().iter().any(|r| r.home == hex) {
        lines.push(
            if world.rooter_named() {
                "Лёжка роюна"
            } else {
                "Трава примята: чья-то лёжка"
            }
            .into(),
        );
    }
    if let Some(f) = world.fences().iter().find(|f| f.pos == hex) {
        let who = world.name_of(f.by).unwrap_or("кто-то");
        let state = if world.frail(f) > 0.75 {
            "Плетень покосился"
        } else if !f.cane {
            "Плетень из веток"
        } else {
            "Плетень из бамбука"
        };
        lines.push(format!("{state}. Чья работа: {who}"));
        lines.extend(facts(world, &[Truth::Wattle]));
    }
    if world.tile(hex).is_some_and(|t| world.crumbly(t) > 0.0) {
        lines.push("Земля здесь рыхлая".into());
        lines.extend(facts(world, &[Truth::LooseGrows]));
    }
    if let Some(b) = world.baits().iter().find(|b| b.pos == hex) {
        let who = world.name_of(b.by).unwrap_or("кто-то");
        lines.push(format!("Угощение для зверя, положено в стороне: {who}"));
    }
    if let Some(h) = world.heaps().iter().find(|h| h.pos == hex) {
        lines.push(
            if world.mouldy(h) < 0.4 {
                "Куча гнилого"
            } else {
                "Куча гнилого заросла плесенью"
            }
            .into(),
        );
        lines.extend(facts(world, &[Truth::Compost]));
    }
    if let Some(r) = world.ruts().iter().find(|r| r.pos == hex) {
        lines.push(
            if r.loss == Some(Loss::Bed) {
                "Грядка вывернута"
            } else {
                "Земля изрыта, лежат комья"
            }
            .into(),
        );
    }
    if world.scraps().iter().any(|s| s.pos == hex) {
        lines.push("Валяется огрызок".into());
    }
    if world.still(hex) {
        lines.push("Вода стоячая, в ряске".into());
        lines.extend(facts(world, &[Truth::StillGripes, Truth::BoiledSafe]));
    }
    if tile.dug && tile.terrain == Terrain::Water {
        lines.push("Берега ровные: это выкопано".into());
    }
    if world.moat_planned(hex) {
        lines.push("Здесь роют ров".into());
    } else if world.gate() == Some(hex) && world.stats().moat > 0 {
        lines.push("Проход во рву".into());
    }
    if !tile.heap.is_empty() {
        lines.push(format!("Не хватает кубиков: {}", world.missing(hex)));
    }
    lines
}

fn wood(world: &World, tile: &Tile) -> Lines {
    let name = if tile.sticks > 0 { "Дерево" } else { "Голый ствол" };
    let mut lines = vec![name.into(), capital(&tile.breed.label())];
    lines.extend(heat(world, tile.breed));
    if tile.sticks == 0 {
        lines.extend(facts(world, &[Truth::Yields(Tool::Axe, Thing::Trunk)]));
        if tile.bare {
            lines.push("Кора уже снята".into());
        }
    }
    lines
}

/// Пока никто не видел, как дерево горит, о жаре не говорят вовсе.
fn heat(world: &World, breed: Breed) -> Option<String> {
    if !knows(world, Truth::Burns(Fuel::Wood)) {
        return None;
    }
    let known = world.settlers().iter().find_map(|s| s.ember(breed));
    Some(known.map_or("Как горит, ещё никто не знает".into(), |e| capital(e.heat.label())))
}

fn ore(world: &World, ore: Ore) -> String {
    let known = world.settlers().iter().filter_map(|s| s.assay(ore)).max_by_key(|a| a.worked);
    known.map_or("На что годится, ещё никто не знает".into(), |a| capital(a.label()))
}

fn soil(world: &World, cube: Cube) -> Lines {
    let (name, truth, good) = match cube.matter {
        Matter::Turf => ("земля", Truth::RichSoil, ["Растёт медленно", "Растёт обычно", "Растёт быстро"]),
        Matter::Clay => ("глина", Truth::DenseClay, ["Непрочная", "Средней крепости", "Самая крепкая"]),
        Matter::Brick => {
            ("кирпич", Truth::BrickHolds, ["Жар держит плохо", "Жар держит средне", "Жар держит лучше всех"])
        }
    };
    let shade = match cube.grade {
        0 => "Светлая",
        1 => "Средняя",
        _ => "Тёмная",
    };
    let known = knows(world, truth).then(|| good[cube.grade as usize].into());
    std::iter::once(format!("{shade} {name}")).chain(known).collect()
}

/// Что люди знают о еде: свой опыт важнее слухов.
pub fn taste(world: &World, food: Food) -> Lines {
    let known = world.settlers().iter().filter_map(|s| s.belief(food)).filter(|b| b.sure);
    match known.min_by_key(|b| b.told_by.is_some()) {
        Some(b) => vec![capital(&b.savour.label())],
        None => vec!["Ещё никто не пробовал".into()],
    }
}

/// Чем люди считают эту траву. Правы ли они, игрок знает не больше их.
fn remedy(world: &World, herb: Herb) -> Lines {
    let trusts = |ail: Ail| world.settlers().iter().any(|s| s.cures().any(|c| (c.1, c.2) == (Remedy::Herb(herb), ail)));
    Ail::ALL.into_iter().filter(|&a| trusts(a)).map(|a| format!("Говорят, помогает {}", a.against())).collect()
}

/// Запас: что это и на что годится, насколько это уже известно.
pub fn stocked(world: &World, item: Item) -> Lines {
    let mut lines = vec![capital(&item.label())];
    let hand = |thing| Truth::Yields(Tool::Hand, thing);
    let truths: &[Truth] = match item {
        Item::Wood(Cut::Stick) => &[Truth::Burns(Fuel::Wood), Truth::Wedge, Truth::Axe, Truth::Adze],
        Item::Wood(Cut::Billet) => &[Truth::Burns(Fuel::Wood), Truth::Yields(Tool::Adze, Thing::Billet)],
        Item::Wood(Cut::Log) => {
            &[Truth::Burns(Fuel::Wood), Truth::Yields(Tool::Wedge, Thing::Log), Truth::Yields(Tool::Axe, Thing::Log)]
        }
        Item::Wood(Cut::Plank) => {
            lines.push("Из досок перебирают стол, лавки и кровати".into());
            &[]
        }
        Item::Wood(Cut::Bark) => {
            if !world.tablets().is_empty() {
                lines.push("На коре вырезают знаки".into());
            }
            &[Truth::SuppleBark]
        }
        Item::Fiber => {
            lines.extend(worn(world, item).then(|| "Идёт на одежду".into()));
            &[hand(Thing::Fiber), Truth::SuppleFiber, Truth::Burns(Fuel::Fiber)]
        }
        Item::Cane => &[hand(Thing::Cane), Truth::Burns(Fuel::Cane)],
        Item::Pelt => {
            lines.extend(worn(world, item).then(|| "Идёт на одежду".into()));
            &[Truth::Burns(Fuel::Pelt), Truth::Drum]
        }
        Item::Cube(Matter::Clay) => {
            &[Truth::DryHardens, Truth::WetCracks, Truth::Burns(Fuel::Clay), Truth::DenseClay, Truth::ClayCool]
        }
        Item::Cube(Matter::Turf) => &[Truth::RichSoil, Truth::Burns(Fuel::Turf), Truth::SmokeKeeps],
        Item::Cube(Matter::Brick) => &[Truth::BrickHolds],
        Item::Oil => &[Truth::Press, Truth::Lamp, Truth::Burns(Fuel::Oil)],
        Item::Char => &[Truth::Char, Truth::Burns(Fuel::Char), Truth::Blade],
        Item::Lamp => {
            lines.push("С ней ходят во тьму: светит тусклее факела, зато дольше".into());
            if !world.lamp_ready() {
                lines.push("Сейчас в неё нечего налить".into());
            }
            &[Truth::Lamp]
        }
        Item::Brew(kind) => {
            lines = vec![if knows(world, Truth::Foams) { "Брага" } else { "Запенившаяся похлёбка" }.into()];
            lines.push(format!("Из такого: {} плод", kind.label()));
            &[Truth::Foams, Truth::Brew]
        }
        Item::Herb(h) | Item::Sheaf(h) => {
            lines.extend(remedy(world, h));
            &[Truth::HerbsKeep]
        }
        Item::Fruit(_) | Item::Stew(_) | Item::Water => &[],
    };
    lines.extend(facts(world, truths));
    if let Item::Wood(cut) = item {
        for breed in world.stocked_breeds(cut, 3) {
            let Some(heat) = heat(world, breed) else { continue };
            let line = format!("{}: {}", capital(&breed.label()), heat.to_lowercase());
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    if lines.len() == 1 {
        lines.push("На что годится, ещё никто не знает".into());
    }
    lines
}

pub fn larder(world: &World, food: Food, state: State, n: u32) -> Lines {
    let name = if food.prep == Prep::Stewed {
        format!("Похлёбка: {} плод", food.kind.label())
    } else {
        capital(&food.kind.label()) + " плод"
    };
    let mut lines = vec![name, format!("В запасе: {n}")];
    lines.extend(match state {
        State::Fresh => None,
        State::Wilted if knows(world, Truth::Rots) => Some("Вялый: не так сытен и скоро сгниёт".into()),
        State::Wilted => Some("Вялый: уже не так сытен".into()),
        State::Rotten => Some("Гнилой: такое едят только с голоду".into()),
        State::Soaked => Some("Полежал в воде: мокрое долго не хранится".into()),
        State::Dried => Some("Сушёный: не гниёт, но менее сытен, и после него хочется пить".into()),
    });
    lines.extend(taste(world, food));
    lines
}

/// Что значит полоска в карточке.
pub fn gauge(name: &str) -> Option<&'static str> {
    Some(match name {
        "Здоровье" => "Убывает от голода, холода и ран",
        "Сытость" => "Убывает сама, пополняется едой",
        "Бодрость" => "Восстанавливается сном, а шум ему мешает",
        "Тепло" => "Убывает во тьме. Помогают огонь и одежда",
        "Настроение" => "Складывается из того, что на душе",
        "Выдержка" => "Когда кончается, человек срывается",
        "Общение" => "Пополняется разговорами",
        "Интерес" => "Пополняется отдыхом и новыми затеями",
        "Греет" => "Сколько холода не пропускает одежда",
        "Защищает" => "Насколько одежда спасает от ударов",
        _ => return None,
    })
}

/// Ходит ли кто-нибудь в сшитом из этого.
fn worn(world: &World, item: Item) -> bool {
    world.settlers().iter().flat_map(|s| &s.garments).any(|g| g.kind.cost().0 == item)
}

fn knows(world: &World, truth: Truth) -> bool {
    world.settlers().iter().any(|s| s.holds(truth))
}

fn facts(world: &World, truths: &[Truth]) -> Lines {
    let known = truths.iter().filter(|&&t| knows(world, t));
    known.map(|t| t.label()).map(|(what, how)| format!("{} = {how}", capital(&what))).collect()
}

fn capital(line: &str) -> String {
    let mut letters = line.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + letters.as_str())
}
