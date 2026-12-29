//! Секреты ремёсел. Знать, что из палки, скола и верёвки выходит топор, мало:
//! нужно ещё знать, как вязать. Верный ответ здесь тот же, что и в жизни.
//!
//! Секрет находят неудачами или подсматривают у мастера, если смотрят внимательно.
//! Словами и знаками на коре ремеслу не научить: они предупреждают лишь о частой ошибке, а рассказ
//! у костра — о той, что случилась с рассказчиком.
//! Мастер делает и для других, поэтому сами они не учатся. Сделанное руками помнится долго,
//! увиденное — вдвое меньше, а без дела забывается всё. Когда секрет не помнит никто,
//! он утрачен: инструменты износятся, и путь к новым придётся искать заново.

use crate::lore::Source;
use crate::tale::Outcome;
use crate::{Fate, Note, Pursuit, Settler, Truth, World, noise};

const FEELING_TICKS: u64 = 1_500;

pub(crate) const SIGHT: u32 = 4;
/// Частая ошибка: о ней рассказывают и пишут.
const PITFALL: u8 = 1;

/// Одна тонкость ремесла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Soak,
    Knot,
    Temper,
    Hearth,
    Heat,
    Blow,
    Edge,
    Vault,
    Draft,
    Wick,
    Bowl,
    Taper,
    Char,
    Cover,
    Smoke,
    Slice,
    Store,
    Leaven,
    Warmth,
    Hide,
    Tension,
}

impl Aspect {
    pub const COUNT: usize = 21;
    pub const ALL: [Aspect; Self::COUNT] = [
        Aspect::Soak,
        Aspect::Knot,
        Aspect::Temper,
        Aspect::Hearth,
        Aspect::Heat,
        Aspect::Blow,
        Aspect::Edge,
        Aspect::Vault,
        Aspect::Draft,
        Aspect::Wick,
        Aspect::Bowl,
        Aspect::Taper,
        Aspect::Char,
        Aspect::Cover,
        Aspect::Smoke,
        Aspect::Slice,
        Aspect::Store,
        Aspect::Leaven,
        Aspect::Warmth,
        Aspect::Hide,
        Aspect::Tension,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Aspect::Soak => "верёвка",
            Aspect::Knot => "обмотка",
            Aspect::Temper => "глина",
            Aspect::Hearth => "обжиг",
            Aspect::Heat => "жар",
            Aspect::Blow => "удар",
            Aspect::Edge => "кромка",
            Aspect::Vault => "свод",
            Aspect::Draft => "печь",
            Aspect::Wick => "фитиль",
            Aspect::Bowl => "плошка",
            Aspect::Taper => "скос",
            Aspect::Char => "остриё",
            Aspect::Cover => "укрытие",
            Aspect::Smoke => "дым",
            Aspect::Slice => "нарезка",
            Aspect::Store => "хранение",
            Aspect::Leaven => "закваска",
            Aspect::Warmth => "место",
            Aspect::Hide => "кожа",
            Aspect::Tension => "натяжка",
        }
    }

    /// Что можно попробовать и что из этого выходит. Первый ответ верный.
    const fn ways(self) -> [(&'static str, &'static str); 3] {
        match self {
            Aspect::Soak => {
                [("мокрая", "гнётся и ложится плотно"), ("сухая", "лопнула на изгибе"), ("жирная", "соскользнула")]
            }
            Aspect::Knot => {
                [("крест-накрест", "не шелохнётся"), ("кольцом", "скол выпал"), ("одним узлом", "скол провернулся")]
            }
            Aspect::Temper => {
                [("с песком", "сохнет ровно"), ("чистая", "пошла трещинами"), ("с галькой", "галька разорвала стенку")]
            }
            Aspect::Hearth => [
                ("сперва у жара, потом в огонь", "прокалилась насквозь"),
                ("сразу в пламя", "лопнула от жара"),
                ("на остывших углях", "размокла, как сырая"),
            ],
            Aspect::Heat => [
                ("до тёмно-красного", "мнётся, как воск"),
                ("холодная", "треснула под камнем"),
                ("добела", "потекла в золу"),
            ],
            Aspect::Blow => [
                ("часто и легко, к краю", "вытянулось лезвие"),
                ("сильно в середину", "вышла лепёшка"),
                ("по самому краю", "край расслоился"),
            ],
            Aspect::Edge => [
                ("отбить холодной", "кромка стала твёрдой"),
                ("оставить калёной", "кромка смялась"),
                ("только заточить", "кромка сразу затупилась"),
            ],
            Aspect::Vault => [
                ("на подпорке из палок", "держит сам себя"),
                ("одним махом", "осел внутрь"),
                ("плоский", "треснул посередине"),
            ],
            Aspect::Draft => [
                ("с топкой внизу и дырой вверху", "огонь гудит"),
                ("глухая", "дым задушил огонь"),
                ("с дырой сбоку", "жар ушёл мимо"),
            ],
            Aspect::Wick => [
                ("кручёный, наполовину в масле", "сам тянет масло"),
                ("сухой", "сгорел за миг"),
                ("утопленный", "захлебнулся"),
            ],
            Aspect::Bowl => [
                ("с носиком", "фитиль лежит и не тонет"),
                ("плоская", "масло растеклось"),
                ("глубокая", "огонь задохнулся"),
            ],
            Aspect::Taper => [
                ("пологий", "входит в трещину и не выскакивает"),
                ("крутой", "выскочил из трещины"),
                ("тонкий, как игла", "обломился"),
            ],
            Aspect::Char => [
                ("подсушить над жаром", "стало твёрдым"),
                ("сырое", "смялось под камнем"),
                ("сунуть в пламя", "сгорело"),
            ],
            Aspect::Cover => [
                ("наглухо, с отдушиной сверху", "тлеет ровно"),
                ("оставлять щели", "выгорело в золу"),
                ("набрасывать горой", "задохнулось и погасло"),
            ],
            Aspect::Smoke => [
                ("ждать, пока посинеет и пропадёт", "внутри звонкий уголь"),
                ("вскрывать под белым", "внутри сырые головни"),
                ("разгребать горячим", "вспыхнуло и сгорело"),
            ],
            Aspect::Slice => [
                ("ломтями", "высохло насквозь"),
                ("целиком", "снаружи корка, внутри гниль"),
                ("в кашу", "стекло в золу"),
            ],
            Aspect::Leaven => [
                ("подлить старой пены", "забродило"),
                ("оставить как есть", "скисло"),
                ("сперва вскипятить", "так и не забродило"),
            ],
            Aspect::Warmth => {
                [("у тёплого бока костра", "бродит ровно"), ("в углях", "сварилось"), ("в тени", "уснуло")]
            }
            Aspect::Hide => [
                ("выскоблить дочиста", "тонкая и звонкая"),
                ("натягивать мехом наружу", "только шлёпает"),
                ("опалить в огне", "съёжилась и треснула"),
            ],
            Aspect::Tension => [
                ("мокрой, сохнуть у костра", "высохла и стала тугой"),
                ("тянуть сухую", "провисла"),
                ("держать над самым огнём", "лопнула"),
            ],
            Aspect::Store => [
                ("подвешивать", "не гниёт"),
                ("сваливать в кучу", "отсырело и сгнило"),
                ("класть в траву", "заплесневело"),
            ],
        }
    }

    /// Чего не делать: только это и можно передать словами.
    pub fn warning(self) -> String {
        format!("{}: не {}", self.label(), self.way(PITFALL).0)
    }

    /// Как делают и чем кончается.
    pub fn way(self, choice: u8) -> (&'static str, &'static str) {
        self.ways()[choice as usize % 3]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    /// Привязать скол или лезвие к палке.
    Binding,
    Pottery,
    Smithing,
    Masonry,
    Lampwork,
    /// Острить клинья.
    Wedging,
    Charring,
    Drying,
    Brewing,
    /// Натягивать кожу.
    Drumming,
}

impl Craft {
    pub const ALL: [Craft; 10] = [
        Craft::Binding,
        Craft::Pottery,
        Craft::Smithing,
        Craft::Masonry,
        Craft::Lampwork,
        Craft::Wedging,
        Craft::Charring,
        Craft::Drying,
        Craft::Brewing,
        Craft::Drumming,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Craft::Binding => "Вязать инструмент",
            Craft::Pottery => "Обжигать горшки",
            Craft::Smithing => "Ковать руду",
            Craft::Masonry => "Класть печь",
            Craft::Lampwork => "Делать лампы",
            Craft::Wedging => "Острить клинья",
            Craft::Charring => "Выжигать уголь",
            Craft::Drying => "Сушить плоды",
            Craft::Brewing => "Ставить брагу",
            Craft::Drumming => "Делать барабаны",
        }
    }

    pub fn aspects(self) -> &'static [Aspect] {
        match self {
            Craft::Binding => &[Aspect::Soak, Aspect::Knot],
            Craft::Pottery => &[Aspect::Temper, Aspect::Hearth],
            Craft::Smithing => &[Aspect::Heat, Aspect::Blow, Aspect::Edge],
            Craft::Masonry => &[Aspect::Vault, Aspect::Draft],
            Craft::Lampwork => &[Aspect::Wick, Aspect::Bowl],
            Craft::Wedging => &[Aspect::Taper, Aspect::Char],
            Craft::Charring => &[Aspect::Cover, Aspect::Smoke],
            Craft::Drying => &[Aspect::Slice, Aspect::Store],
            Craft::Brewing => &[Aspect::Leaven, Aspect::Warmth],
            Craft::Drumming => &[Aspect::Hide, Aspect::Tension],
        }
    }
}

/// Что человек помнит об одной тонкости: верный способ или тот, который не годится.
#[derive(Clone, Copy, Debug)]
pub struct Knack {
    pub aspect: Aspect,
    pub choice: u8,
    pub from: Source,
    /// Когда вспоминал об этом в последний раз и сколько раз делал сам.
    last: u64,
    times: u32,
}

impl Knack {
    pub fn right(&self) -> bool {
        self.choice == 0
    }
}

impl Settler {
    pub fn knows_how(&self, aspect: Aspect) -> bool {
        self.knacks.iter().any(|k| k.aspect == aspect && k.right())
    }

    /// Обжигался ли на этом сам.
    pub(crate) fn has_flubbed(&self, aspect: Aspect, choice: u8) -> bool {
        self.knacks.iter().any(|k| k.aspect == aspect && k.choice == choice && k.times > 0)
    }

    pub(crate) fn warned(&self, aspect: Aspect) -> bool {
        self.knacks.iter().any(|k| k.aspect == aspect && (k.right() || k.choice == PITFALL))
    }

    /// Знает ли ремесло целиком.
    pub fn master_of(&self, craft: Craft) -> bool {
        craft.aspects().iter().all(|&a| self.knows_how(a))
    }

    /// Сколько тиков это держится в памяти. Память у всех разная, а руки помнят дольше головы.
    fn span(&self, k: &Knack) -> f32 {
        let memory = 12_000.0 + 14_000.0 * noise::hash01(self.face, 19, 0, 0);
        let hands = if k.times == 0 { 0.5 } else { 1.0 + 0.3 * k.times.min(5) as f32 };
        memory * hands * (1.0 + 0.5 * self.practice[Pursuit::Making as usize])
    }

    /// Насколько свежо воспоминание: 1 — только что, 0 — забыто.
    pub fn freshness(&self, k: &Knack, now: u64) -> f32 {
        (1.0 - now.saturating_sub(k.last) as f32 / self.span(k)).max(0.0)
    }

    pub(crate) fn retain(&mut self, aspect: Aspect, choice: u8, from: Source, now: u64, by_hand: bool) {
        if choice == 0 {
            // Зная верное, о негодном не думают.
            self.knacks.retain(|k| k.aspect != aspect || k.right());
        } else if self.knows_how(aspect) {
            return;
        }
        match self.knacks.iter_mut().find(|k| k.aspect == aspect && k.choice == choice) {
            Some(k) => (k.last, k.times) = (now, k.times + by_hand as u32),
            None => self.knacks.push(Knack { aspect, choice, from, last: now, times: by_hand as u32 }),
        }
    }

    /// Угадывать в ремесле больше нечего: у каждой тонкости верное либо известно, либо только оно и не опробовано.
    pub fn worked_out(&self, craft: Craft) -> bool {
        let wrong = |a: Aspect, c: u8| self.knacks.iter().any(|k| k.aspect == a && k.choice == c);
        craft.aspects().iter().all(|&a| self.knows_how(a) || (wrong(a, 1) && wrong(a, 2)))
    }

    /// Брался ли уже за это ремесло. Неудача раззадоривает.
    pub fn stung_by(&self, craft: Craft) -> bool {
        self.knacks.iter().any(|k| craft.aspects().contains(&k.aspect))
    }
}

impl World {
    /// Кому из своих не хватает топора.
    pub(crate) fn axeless(&self, me: u32) -> Option<usize> {
        let lacks = |o: &Settler| o.id != me && !o.has_axe && self.is_safe(o.pos);
        (0..self.settlers.len()).find(|&j| lacks(&self.settlers[j]))
    }

    /// Довести дело до конца получается, только если верна каждая тонкость.
    /// Чего человек не знает, то угадывает, а отвергнутое уже не повторяет.
    pub(crate) fn attempt(&mut self, i: usize, craft: Craft) -> bool {
        let choices: Vec<u8> = craft.aspects().iter().map(|&a| self.hunch_at(i, a)).collect();
        self.outcome(i, craft, &choices)
    }

    /// Как человек поступит: если знает, то верно, а иначе наугад, но не так, как уже не вышло.
    pub(crate) fn hunch_at(&self, i: usize, aspect: Aspect) -> u8 {
        let s = &self.settlers[i];
        // Руки у пьяного не слушаются, даже если он мастер.
        let fumble = self.odds(crate::odds::Chance::Fumble) * (0.5 + s.drunkenness());
        if s.drunk() && noise::hash01(self.seed ^ 443, s.id as i64, self.tick as i64, aspect as i64) < fumble {
            return 1 + (self.tick % 2) as u8;
        }
        if s.knows_how(aspect) || self.binds_wet(s, aspect) {
            return 0;
        }
        let ruled_out = |c: u8| s.knacks.iter().any(|k| k.aspect == aspect && k.choice == c);
        let open: Vec<u8> = (0..3).filter(|&c| !ruled_out(c)).collect();
        let roll = noise::hash(self.seed ^ 283, s.id as i64, self.tick as i64, aspect as i64);
        open.get((roll % open.len().max(1) as u64) as usize).copied().unwrap_or(0)
    }

    /// Что вышло, если делать так.
    pub(crate) fn outcome(&mut self, i: usize, craft: Craft, choices: &[u8]) -> bool {
        let (now, pos, name) = (self.tick, self.settlers[i].pos, self.settlers[i].name);
        let near: Vec<usize> = (0..self.settlers.len())
            .filter(|&j| j != i && self.settlers[j].pos.distance(pos) <= SIGHT && !self.settlers[j].asleep())
            .collect();
        for (&aspect, &choice) in craft.aspects().iter().zip(choices) {
            if choice == 0 {
                continue;
            }
            // Неудачу видят все, кто рядом.
            self.settlers[i].retain(aspect, choice, Source::Seen, now, true);
            for &j in &near {
                self.settlers[j].retain(aspect, choice, Source::Seen, now, false);
            }
            let (how, end) = aspect.way(choice);
            self.stats.flops += 1;
            self.live_openly(i, Outcome::Flop(aspect, choice));
            self.settlers[i].speech = Some(("Эх, не то!", now + 40));
            self.log(format!("{name}, неудача: {} {how} — {end}", aspect.label()));
            return false;
        }
        for &aspect in craft.aspects() {
            self.settlers[i].retain(aspect, 0, Source::Seen, now, true);
            if !self.secrets[aspect as usize] {
                self.secrets[aspect as usize] = true;
                let (how, end) = aspect.way(0);
                self.log(format!("{name}, секрет: {} {how} — {end}", aspect.label()));
            }
        }
        // Кто видел, теперь знает, к кому идти.
        let me = self.settlers[i].id;
        for &j in &near {
            self.settlers[j].rely(craft, me, now);
        }
        // Со стороны за раз подмечают что-то одно, и то если дело по душе.
        let odds = self.odds(crate::odds::Chance::Heed);
        // Чем чаще смотрел, тем вернее подметит.
        for j in near {
            let s = &self.settlers[j];
            let heed = odds * (0.25 + s.fondness(Pursuit::Making).clamp(0.0, 1.0));
            let Some(aspect) = craft.aspects().iter().copied().find(|&a| !s.knows_how(a)) else { continue };
            if self.dawns(j, crate::odds::Glimpse::Aspect(aspect), heed) {
                self.settlers[j].retain(aspect, 0, Source::Seen, now, false);
            }
        }
        true
    }

    /// Тонкость, о которой первый может предупредить второго.
    pub(crate) fn knack_for(&self, from: &Settler, to: &Settler) -> Option<Aspect> {
        Aspect::ALL.into_iter().find(|&a| from.knows_how(a) && !to.warned(a))
    }

    pub(crate) fn teach_knack(&mut self, from: usize, to: usize, aspect: Aspect) {
        let (teacher, name, pupil) = (self.settlers[from].id, self.settlers[from].name, self.settlers[to].name);
        self.settlers[to].retain(aspect, PITFALL, Source::Told(teacher), self.tick, false);
        self.stats.taught += 1;
        self.log(format!("{name} и {pupil}, о ремесле: {}", aspect.warning()));
    }

    /// Прочитанное с коры тоже держится, только пока помнишь.
    pub(crate) fn read_knack(&mut self, i: usize, aspect: Aspect, by: u32) -> bool {
        let news = !self.settlers[i].warned(aspect);
        self.settlers[i].retain(aspect, PITFALL, Source::Carved(by), self.tick, false);
        news
    }

    /// Без дела забывается всё. Секрет, который не помнит никто, утрачен.
    pub(crate) fn fade(&mut self) {
        if !self.tick.is_multiple_of(50) {
            return;
        }
        let now = self.tick;
        for s in &mut self.settlers {
            let old = std::mem::take(&mut s.knacks);
            let (kept, gone): (Vec<_>, Vec<_>) = old.into_iter().partition(|k| s.freshness(k, now) > 0.0);
            s.knacks = kept;
            for k in &gone {
                // Забытое захочется перечитать.
                let about = |n: &Note| matches!(n, Note::Way(a) if *a == k.aspect);
                let signs = self.tablets.iter().flat_map(|t| &t.signs).filter(|x| about(&x.note));
                for sign in signs {
                    s.read.retain(|&id| id != sign.id);
                }
            }
        }
        for aspect in Aspect::ALL {
            let known = self.settlers.iter().any(|s| s.knows_how(aspect));
            if self.secrets[aspect as usize] && !known {
                self.stats.forgotten += 1;
                let mut signs = self.tablets.iter().flat_map(|t| &t.signs);
                let carved = signs.any(|s| matches!(s.note, Note::Way(a) if a == aspect));
                let rest = if carved {
                    "на коре лишь то, чего не делать"
                } else {
                    "никто больше не помнит"
                };
                self.log(format!("Секрет утрачен: {} {} — {rest}", aspect.label(), aspect.way(0).0));
            }
            self.secrets[aspect as usize] = known;
        }
    }

    /// Насколько стирает топор одна работа. Закон мира, бросается один раз.
    pub(crate) fn axe_wear(&self) -> f32 {
        1.0 / self.law(crate::odds::Law::AxeLasts)
    }

    /// Инструмент поработал, и по нему это видно.
    pub(crate) fn wear_axe(&mut self, i: usize) {
        let wear = self.axe_wear();
        let s = &mut self.settlers[i];
        s.axe_wear += wear;
        if s.axe_wear >= 1.0 {
            (s.has_axe, s.axe_wear) = (false, 0.0);
            let name = s.name;
            self.log(format!("{name}: топор развалился"));
        }
    }

    /// Насколько мнёт клин одно бревно. Дерево по дереву долго не служит.
    pub(crate) fn wedge_wear(&self) -> f32 {
        1.0 / self.law(crate::odds::Law::WedgeLasts)
    }

    pub(crate) fn wear_wedge(&mut self, i: usize) {
        let wear = self.wedge_wear();
        let s = &mut self.settlers[i];
        s.wedge_wear += wear;
        if s.wedge_wear >= 0.999 {
            (s.has_wedge, s.wedge_wear) = (false, 0.0);
            let name = s.name;
            self.log(format!("{name}: клин размочалился"));
        }
    }

    /// Кому из своих нечем колоть брёвна.
    pub(crate) fn wedgeless(&self, me: u32) -> Option<usize> {
        self.settlers.iter().position(|o| o.id != me && !o.has_wedge && !o.has_axe && self.is_safe(o.pos))
    }

    /// Палка под сколом становится клином.
    pub(crate) fn whittle(&mut self, i: usize) -> bool {
        let s = &mut self.settlers[i];
        if !(s.has_stick && s.has_flake) {
            return false;
        }
        s.draw_stick();
        if !self.attempt(i, Craft::Wedging) {
            return false;
        }
        let (me, name, until) = (self.settlers[i].id, self.settlers[i].name, self.tick + FEELING_TICKS);
        // Свой уже есть: этот — тому, кому колоть нечем.
        match self.wedgeless(me).filter(|_| self.settlers[i].has_wedge) {
            Some(j) => {
                let o = &mut self.settlers[j];
                (o.has_wedge, o.wedge_wear) = (true, 0.0);
                o.realize(Truth::Wedge, Source::Told(me));
                o.feel(("клин в подарок", 4.0), until);
                let (id, other) = (o.id, o.name);
                self.settlers[i].feel(("сделано для другого", 5.0), until);
                self.change_regard(id, me, (2.0, 1.0, 3.0));
                self.log(format!("{name} делает клин — новый хозяин: {other}"));
            }
            None => (self.settlers[i].has_wedge, self.settlers[i].wedge_wear) = (true, 0.0),
        }
        self.witness(i, Truth::Wedge);
        true
    }

    /// Металл стачивается тем медленнее, чем он износостойче. Пока цело лезвие, обмотку подтягивают.
    pub(crate) fn wear_adze(&mut self, i: usize) {
        let Some(ore) = self.settlers[i].adze else { return };
        let lasting = match self.ores.nature(ore) {
            Fate::Metal { wear, .. } => wear,
            _ => 1.0,
        };
        let wear = self.axe_wear() * 0.5 / lasting;
        let s = &mut self.settlers[i];
        s.adze_wear += wear;
        if s.adze_wear >= 1.0 {
            (s.adze, s.adze_wear) = (None, 0.0);
            let name = s.name;
            self.log(format!("{name}: тесло сточилось до обуха"));
        }
    }

    /// Руда в огне показывает себя: горючая вспыхивает, из остальных куют лезвие.
    /// Неудачную заготовку можно перековать.
    pub(crate) fn forge(&mut self, i: usize) -> bool {
        let Some(ore) = self.settlers[i].ore.filter(|_| self.settlers[i].has_stone) else { return false };
        if self.furnace().is_some_and(|k| !k.lit()) {
            return false;
        }
        self.notice_brick(i);
        match self.ores.nature(ore) {
            Fate::Burns(_) => {
                self.stoke(i, self.forge_place());
                self.settlers[i].speech = Some(("Камень горит!", self.tick + 40));
                return false;
            }
            Fate::Soft => {
                // Растеклась, и ковать больше нечего. Застывшая лужица остаётся блестеть у огня.
                self.settlers[i].ore = None;
                self.yard.spill = Some(ore);
                self.assess(i, ore, true);
                self.settlers[i].speech = Some(("Потекла, как вода!", self.tick + 40));
                return false;
            }
            Fate::Metal { .. } if !self.coaled() || self.furnace().is_none() => {
                self.assess(i, ore, false);
                self.settlers[i].speech = Some(("Жару мало!", self.tick + 40));
                return false;
            }
            Fate::Metal { .. } => {}
        }
        let fire = self.fire_at();
        match self.yard.kiln.as_mut().filter(|k| k.done) {
            Some(kiln) => kiln.fuel = (kiln.fuel - 1.0).max(0.0),
            None => self.lamps[fire].fuel = (self.lamps[fire].fuel - 1.0).max(0.0),
        }
        if !self.attempt(i, Craft::Smithing) {
            return false;
        }
        self.assess(i, ore, true);
        let s = &mut self.settlers[i];
        (s.ore, s.blade) = (None, Some(ore));
        self.witness(i, Truth::Blade);
        true
    }

    /// Лезвие, палка и верёвка становятся теслом.
    pub(crate) fn haft(&mut self, i: usize) -> bool {
        let s = &mut self.settlers[i];
        if !(s.blade.is_some() && s.has_stick && s.has_rope) {
            return false;
        }
        s.has_rope = false;
        if !self.attempt(i, Craft::Binding) {
            return false;
        }
        let s = &mut self.settlers[i];
        (s.adze, s.adze_wear) = (s.blade.take(), 0.0);
        s.draw_stick();
        self.witness(i, Truth::Adze);
        true
    }
}
