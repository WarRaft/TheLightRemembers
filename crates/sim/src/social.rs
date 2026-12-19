//! Чем люди занимают друг друга и себя. Это таблицы: новое взаимодействие —
//! новая строка, код менять не нужно.

use crate::Slots;

const BODY: Slots = Slots::ALL;
const HEAD: Slots = Slots::HEAD;
const TALK_HANDS: Slots = Slots::HEAD.and(Slots::HANDS);

/// Разговор, в котором передают знание.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lore {
    Tell,
    Ask,
}

/// Взаимодействие с другим человеком.
pub struct Talk {
    pub verb: &'static str,
    /// Как это назовёт летопись.
    pub event: &'static str,
    pub slots: Slots,
    pub ticks: u32,
    /// При каких отношениях уместно.
    pub bond: (f32, f32),
    /// Шутит над собеседником: не удалось — задел.
    pub teasing: bool,
    /// Громко: спящих рядом разбудит.
    pub loud: bool,
    /// Годится, только когда собеседнику плохо.
    pub for_sad: bool,
    /// Только для тех, кто вместе сидит за столом.
    pub seated: bool,
    pub lore: Option<Lore>,
    /// Как меняются отношения, если удалось и если нет.
    pub gain: f32,
    pub loss: f32,
    pub good: (&'static str, f32),
    pub bad: (&'static str, f32),
    pub line: &'static str,
    pub reply: &'static str,
    pub reply_bad: &'static str,
}

const NICE: Talk = Talk {
    verb: "болтать",
    event: "болтовня ни о чём",
    slots: HEAD,
    ticks: 40,
    bond: (-30.0, 100.0),
    teasing: false,
    loud: false,
    for_sad: false,
    seated: false,
    lore: None,
    gain: 4.0,
    loss: -2.0,
    good: ("приятная болтовня", 5.0),
    bad: ("неловкий разговор", -3.0),
    line: "Как ты?",
    reply: "Живём!",
    reply_bad: "Угу…",
};

pub const TALKS: &[Talk] = &[
    NICE,
    Talk {
        verb: "учить",
        event: "рассказ о еде",
        ticks: 45,
        bond: (-40.0, 100.0),
        lore: Some(Lore::Tell),
        good: ("полезный совет", 4.0),
        bad: ("разговор впустую", -2.0),
        line: "Послушай, что я знаю",
        reply: "Запомню!",
        reply_bad: "Не до того.",
        ..NICE
    },
    Talk {
        verb: "расспрашивать",
        event: "расспросы о еде",
        ticks: 40,
        bond: (-40.0, 100.0),
        lore: Some(Lore::Ask),
        gain: 3.0,
        loss: 0.0,
        good: ("полезный совет", 4.0),
        bad: ("загадка без ответа", -1.0),
        line: "А это вообще едят?",
        reply: "Сейчас расскажу",
        reply_bad: "Понятия не имею",
        ..NICE
    },
    Talk {
        verb: "шутить",
        event: "шутка у костра",
        ticks: 30,
        gain: 6.0,
        loss: -5.0,
        good: ("смешная шутка", 9.0),
        bad: ("глупая шутка", -4.0),
        line: "Заходит тень в круг света…",
        reply: "Ха-ха-ха!",
        reply_bad: "Не смешно.",
        ..NICE
    },
    Talk {
        verb: "сплетничать",
        event: "сплетни шёпотом",
        bond: (10.0, 100.0),
        gain: 5.0,
        loss: -4.0,
        good: ("чужие секреты", 6.0),
        line: "Только никому…",
        reply: "Да ну!",
        reply_bad: "Не хочу знать.",
        ..NICE
    },
    Talk {
        verb: "рассказывать",
        event: "история о мире до тьмы",
        slots: TALK_HANDS,
        ticks: 80,
        bond: (0.0, 100.0),
        gain: 7.0,
        good: ("история о солнце", 11.0),
        bad: ("тоска по солнцу", -6.0),
        line: "А помнишь солнце?",
        reply: "Расскажи ещё…",
        reply_bad: "Не надо об этом.",
        ..NICE
    },
    Talk {
        verb: "хвалить",
        event: "доброе слово",
        ticks: 25,
        gain: 6.0,
        loss: -2.0,
        good: ("приятная похвала", 8.0),
        bad: ("пустая лесть", -2.0),
        line: "Без тебя бы пропали",
        reply: "Спасибо!",
        reply_bad: "Подлизываешься?",
        ..NICE
    },
    Talk {
        verb: "делиться страхом",
        event: "разговор о тьме",
        ticks: 60,
        bond: (25.0, 100.0),
        gain: 9.0,
        loss: -3.0,
        good: ("разделённый страх", 10.0),
        bad: ("тревожные мысли", -7.0),
        line: "Она смотрит на нас…",
        reply: "Мы вместе.",
        reply_bad: "Теперь и мне жутко.",
        ..NICE
    },
    Talk {
        verb: "обнимать",
        event: "объятия",
        slots: BODY,
        ticks: 25,
        bond: (40.0, 100.0),
        gain: 8.0,
        loss: -6.0,
        good: ("тёплые объятия", 12.0),
        bad: ("неловкие объятия", -4.0),
        line: "Иди сюда",
        reply: "…",
        reply_bad: "Не сейчас.",
        ..NICE
    },
    Talk {
        verb: "танцевать с",
        loud: true,
        event: "танец вдвоём",
        slots: BODY,
        ticks: 70,
        bond: (45.0, 100.0),
        gain: 9.0,
        loss: -4.0,
        good: ("танец у огня", 13.0),
        bad: ("отдавленные ноги", -3.0),
        line: "Раз-два-три!",
        reply: "Кружи!",
        reply_bad: "Ай, нога!",
        ..NICE
    },
    Talk {
        verb: "утешать",
        event: "утешение",
        ticks: 60,
        bond: (-20.0, 100.0),
        for_sad: true,
        gain: 10.0,
        loss: -2.0,
        good: ("чужая забота", 15.0),
        bad: ("ненужная жалость", -3.0),
        line: "Всё наладится",
        reply: "Спасибо, что рядом",
        reply_bad: "Оставь меня.",
        ..NICE
    },
    Talk {
        verb: "играть в камешки с",
        event: "игра в камешки",
        slots: TALK_HANDS,
        ticks: 90,
        seated: true,
        gain: 8.0,
        loss: -4.0,
        good: ("азартная игра", 11.0),
        bad: ("обидный проигрыш", -4.0),
        line: "Чёт или нечет?",
        reply: "Моя взяла!",
        reply_bad: "Ты жульничаешь!",
        ..NICE
    },
    Talk {
        verb: "чокаться с",
        event: "кружки вместе",
        slots: TALK_HANDS,
        ticks: 30,
        bond: (10.0, 100.0),
        seated: true,
        gain: 7.0,
        loss: -1.0,
        good: ("тост за свет", 9.0),
        bad: ("пролитый отвар", -2.0),
        line: "За свет!",
        reply: "За нас!",
        reply_bad: "Ой, пролилось…",
        ..NICE
    },
    Talk {
        verb: "дразнить",
        event: "дразнилка",
        slots: HEAD,
        ticks: 25,
        bond: (0.0, 100.0),
        teasing: true,
        gain: 3.0,
        loss: -9.0,
        good: ("весёлая перепалка", 5.0),
        bad: ("насмешка", -8.0),
        line: "Трусишка!",
        reply: "Ха, на себя глянь",
        reply_bad: "Это было обидно.",
        ..NICE
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Anywhere,
    Fire,
    /// Сидя за столом.
    Seat,
}

/// Занятие для себя, от скуки.
pub struct Pastime {
    pub verb: &'static str,
    pub object: &'static str,
    pub slots: Slots,
    pub ticks: u32,
    /// Насколько развеивает скуку.
    pub relief: f32,
    pub mood: (&'static str, f32),
    pub line: Option<&'static str>,
    /// Громко: спящих рядом разбудит.
    pub loud: bool,
    pub place: Place,
}

const REST: Pastime = Pastime {
    verb: "смотреть на",
    object: "огонь",
    slots: BODY,
    ticks: 80,
    relief: 45.0,
    mood: ("треск костра", 5.0),
    line: None,
    loud: false,
    place: Place::Fire,
};

pub const PASTIMES: &[Pastime] = &[
    REST,
    Pastime {
        verb: "петь",
        loud: true,
        object: "песню",
        slots: HEAD,
        ticks: 70,
        mood: ("песня у огня", 7.0),
        line: Some("Ой, светлым-светло…"),
        ..REST
    },
    Pastime {
        verb: "плясать",
        loud: true,
        object: "вокруг костра",
        ticks: 60,
        relief: 60.0,
        mood: ("разудалая пляска", 8.0),
        line: Some("Эх!"),
        ..REST
    },
    Pastime {
        verb: "вырезать",
        object: "фигурку",
        slots: Slots::HANDS.and(Slots::LEGS),
        ticks: 120,
        relief: 65.0,
        mood: ("ладная фигурка", 8.0),
        ..REST
    },
    Pastime {
        verb: "жевать",
        object: "травинку",
        slots: HEAD,
        ticks: 50,
        relief: 18.0,
        mood: ("сладкая травинка", 2.0),
        place: Place::Anywhere,
        ..REST
    },
    Pastime {
        verb: "жевать",
        object: "чай",
        slots: HEAD,
        ticks: 60,
        relief: 25.0,
        mood: ("бодрящий чай", 4.0),
        place: Place::Anywhere,
        ..REST
    },
    Pastime {
        verb: "считать",
        object: "искры",
        slots: HEAD,
        ticks: 70,
        relief: 30.0,
        mood: ("сто одна искра", 4.0),
        line: Some("…сорок два, сорок три…"),
        ..REST
    },
    Pastime {
        verb: "показывать",
        object: "тени руками",
        slots: TALK_HANDS,
        relief: 50.0,
        mood: ("ручные тени", 6.0),
        line: Some("Это зайка"),
        ..REST
    },
    Pastime {
        verb: "говорить с",
        object: "собой",
        slots: HEAD,
        ticks: 40,
        relief: 22.0,
        mood: ("умный собеседник", 3.0),
        line: Some("Так, на чём я…"),
        loud: false,
        place: Place::Anywhere,
    },
    Pastime {
        verb: "строить",
        object: "башню из камешков",
        slots: TALK_HANDS,
        ticks: 100,
        relief: 60.0,
        mood: ("башня в семь камней", 7.0),
        line: Some("Не дыши…"),
        loud: false,
        place: Place::Seat,
    },
    Pastime {
        verb: "пить",
        object: "травяной отвар",
        slots: TALK_HANDS,
        ticks: 70,
        relief: 40.0,
        mood: ("кружка отвара", 7.0),
        place: Place::Seat,
        ..REST
    },
    Pastime {
        verb: "чертить",
        object: "карту по памяти",
        slots: TALK_HANDS,
        ticks: 110,
        relief: 60.0,
        mood: ("карта того, чего нет", 6.0),
        line: Some("Тут был лес. Был ведь?"),
        loud: false,
        place: Place::Seat,
    },
];
