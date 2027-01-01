//! Будничные рассказы на общем вечере: о находках и неудачах.
//!
//! Охота и хватка случаются не с каждым, а новый плод, треснувший горшок или светящееся бревно — почти со всеми.
//! Ради такого от дел не отрывают: истории ждут вечера у костра. Знание расходится вместе с рассказом: какой плод
//! сладок, как делать не надо, на что годится находка. Из неудач помнят последнюю, а кто был рядом,
//! тому рассказывать нечего.

use crate::craft::{Aspect, SIGHT};
use crate::fruit::{Food, Hue, Prep, Savour};
use crate::lore::{Fuel, Source, Thing, Tool, Truth};
use crate::sense::nasty;
use crate::tale::Outcome;
use crate::{Settler, World};

/// С какой силы вкус или действие плода стоят рассказа.
const NOTABLE: f32 = 0.35;

/// Что говорят по ходу рассказа и чем его кончает тот, кто всё понял.
pub(crate) struct Script {
    pub lines: [&'static str; 3],
    pub insight: &'static str,
}

const fn script(a: &'static str, b: &'static str, c: &'static str, insight: &'static str) -> Script {
    Script { lines: [a, b, c], insight }
}

fn bad(s: &Savour) -> bool {
    !s.edible || nasty(s)
}

impl World {
    /// Попробовал новое сам, без подсказки. Пресный плод рассказа не стоит.
    pub(crate) fn recall_bite(&mut self, i: usize, food: Food) {
        let s = *self.savour(food);
        if !s.edible || s.force.abs() > NOTABLE || s.taste.abs() > NOTABLE {
            self.live_through(i, Outcome::Bite(food, !bad(&s)));
        }
    }

    /// Случай на глазах у других: кто был рядом, тому потом не рассказывают.
    pub(crate) fn live_openly(&mut self, i: usize, what: Outcome) {
        let (me, pos) = (self.settlers[i].id, self.settlers[i].pos);
        let saw = |s: &&Settler| s.id != me && !s.asleep() && s.pos.distance(pos) <= SIGHT;
        let heard: Vec<u32> = self.settlers.iter().filter(saw).map(|s| s.id).collect();
        self.live_through(i, what);
        if let Some(t) = self.settlers[i].tales.iter_mut().find(|t| t.what == what) {
            t.heard = heard;
        }
    }

    pub(crate) fn bite_script(&self, food: Food) -> Script {
        let s = self.savour(food);
        let look = match food.kind.hue {
            Hue::Red => "Попался мне плод, красный…",
            Hue::Orange => "Попался мне плод, рыжий…",
            Hue::Yellow => "Попался мне плод, жёлтый…",
            Hue::Blue => "Попался мне плод, синий…",
            Hue::Violet => "Попался мне плод, лиловый…",
            Hue::White => "Попался мне плод, белый…",
        };
        let how = match food.prep {
            Prep::Raw => "Дай, думаю, откушу!",
            Prep::Soaked => "Полежал в воде, жую…",
            Prep::Stewed => "Сварился, хлебаю…",
        };
        let end = match s.effect() {
            _ if !s.edible => "А он как камень! Чуть зуб цел…",
            Some("крутит живот") => "И как скрутит живот!",
            Some("клонит в сон") => "И глаза сами закрылись!",
            Some("холодит") => "И мороз по спине!",
            Some("вызывает жажду") => "И пить, пить, пить!",
            Some("тревожит") => "И сердце как заколотится!",
            _ if s.taste < -NOTABLE => "Горький — еле до воды добежать!",
            Some("бодрит") => "И сна ни в одном глазу!",
            Some("греет") => "И внутри как печка!",
            Some("лечит") => "И болеть перестало!",
            Some("успокаивает") => "И на душе спокойно стало…",
            Some("освежает") => "И как воды напиться!",
            _ => "А он сладкий-пресладкий!",
        };
        let insight = match (s.edible, bad(s)) {
            (false, _) => "Такой не разжевать",
            (_, true) => "Такой лучше не ешьте",
            _ => "Попробуйте, не пожалеете!",
        };
        script(look, how, end, insight)
    }
}

pub(crate) fn gripe_script(rotten: bool) -> Script {
    if rotten {
        script("Плод был мягкий, в пятнах…", "Съелось — и ладно…", "А потом как скрутит живот!", "Гнилого не ешьте")
    } else {
        script("Вода в луже тихая, тёплая…", "Глоток, другой…", "А потом как скрутит живот!", "Из лужи не пейте")
    }
}

pub(crate) const CRACK: Script = script(
    "Горшок вышел — загляденье!",
    "Ну, скорей его в огонь…",
    "Трах — и одни черепки!",
    "Сырой в огонь не ставьте",
);

pub(crate) const CUT: Script =
    script("Дело к концу, рука уже ноет…", "Ещё разок, думаю, и всё…", "И прямо по пальцу!", "Устала рука — отдохни");

pub(crate) const TAMED: Script = script(
    "Сижу, плод на ладони…",
    "Зверёк подошёл, нюхает…",
    "Лапки на пальцы — и взял!",
    "Не гоняйте его, он привыкает",
);

pub(crate) const MISSED: Script = script(
    "Жил у нас зверёк под боком…",
    "Щёки набьёт и сидит рядом…",
    "Забрала его нору тьма…",
    "Где живут, там и свет нужен",
);

pub(crate) const SCRATCHED: Script = script(
    "Стоит, рылом поводит…",
    "Ладонь ему на бок — замер…",
    "Жмурится! Ещё и привалился!",
    "Не злой он, просто голодный",
);

pub(crate) const GORED: Script = script(
    "Подхожу — а он щетину дыбом…",
    "Рыло к земле, ногой скребёт…",
    "Как бросится — и я на земле!",
    "Встала щетина — отходите сразу",
);

pub(crate) const UPROOTED: Script = script(
    "Посажено было, росло уже…",
    "Прихожу — яма да комья!",
    "Росток лежит корнем вверх…",
    "Что посажено, он выроет",
);

pub(crate) const ITCH: Script = script(
    "Зверь-то облез, бок красный…",
    "Ну как не погладить?",
    "А наутро на руке кольцо! Чешется!",
    "Плешивого не трогать",
);

/// Как не вышло: за что взялся и чем кончилось.
pub(crate) fn flop_script(aspect: Aspect, choice: u8) -> Script {
    let (start, common, rare) = match aspect {
        Aspect::Soak => ("Вяжу скол к палке…", "Верёвка сухая — и лопнула!", "Верёвка жирная — соскользнула!"),
        Aspect::Knot => ("Вяжу скол к палке…", "Обмотка кольцом — скол выпал!", "Узел один — скол провернулся!"),
        Aspect::Temper => {
            ("Леплю горшок, стараюсь…", "Глина чистая — вся в трещинах!", "В глине галька — стенку порвало!")
        }
        Aspect::Hearth => ("Несу горшок обжигать…", "Сразу в пламя — и лопнул!", "На остывших углях — размок!"),
        Aspect::Heat => ("Грею руду, бью…", "По холодной — и пополам!", "Добела — и утекла в золу!"),
        Aspect::Blow => ("Кую лезвие, стучу…", "Бью в середину — вышла лепёшка!", "Бью по краю — он расслоился!"),
        Aspect::Edge => ("Лезвие почти готово…", "Кромка калёная — и смялась!", "Одна заточка — и сразу тупое!"),
        Aspect::Vault => ("Кладу свод для печи…", "Одним махом — и осел внутрь!", "Плоский — и треснул!"),
        Aspect::Draft => ("Печь готова, разжигаю…", "Глухая — дым огонь и задушил!", "Дыра сбоку — жар ушёл мимо!"),
        Aspect::Wick => ("Ставлю фитиль в лампу…", "Сухой — сгорел за миг!", "Утоп в масле — захлебнулся!"),
        Aspect::Bowl => ("Леплю плошку для лампы…", "Плоская — масло растеклось!", "Глубокая — огонь задохнулся!"),
        Aspect::Taper => ("Острю клин, примеряю…", "Крутой — выскочил из трещины!", "Как игла — и обломился!"),
        Aspect::Char => ("Делаю клину остриё…", "Сырое — смялось под камнем!", "Прямо в пламя — и сгорело!"),
        Aspect::Cover => ("Укрываю угольную кучу…", "Остались щели — всё выгорело!", "Земли горой — огонь и погас!"),
        Aspect::Smoke => ("Куча дымит, жду уголь…", "Дым ещё белый — внутри сырое!", "Разгребаю горячую — вспыхнула!"),
        Aspect::Slice => ("Вешаю плоды сушиться…", "Целиком — а внутри гниль!", "Каша — и вся стекла в золу!"),
        Aspect::Store => ("Убираю сушёное в запас…", "В куче — отсырело и сгнило!", "В траве — заплесневело!"),
        Aspect::Leaven => ("Ставлю брагу, жду пену…", "Без старой пены — скисло!", "Вскипело — и не бродит!"),
        Aspect::Warmth => ("Ищу браге место…", "В углях — и сварилась!", "В тени — и уснула!"),
        Aspect::Hide => ("Готовлю кожу на барабан…", "Мехом наружу — только шлёпает!", "Опалилась — и съёжилась!"),
        Aspect::Tension => ("Тяну кожу на барабан…", "Тяну сухую — провисла!", "Над самым огнём — лопнула!"),
    };
    script(start, "Вроде всё как надо…", if choice == 1 { common } else { rare }, "Вы так не делайте!")
}

/// О каких находках есть что рассказать. Об остальных говорят просто так, без истории.
pub(crate) fn find_script(truth: Truth) -> Option<Script> {
    Some(match truth {
        Truth::EarthGlows => script(
            "Закопали полено, ждём…",
            "Ночью гляжу: земля светится!",
            "Копаю — горит и не жжётся!",
            "Дерево в земле само засветится",
        ),
        Truth::Foxfire => script(
            "Темно, ни огонька…",
            "Гляжу: бревно светится!",
            "Кусок с собой — и руки свободны!",
            "Гнилушка светит без огня",
        ),
        Truth::Yields(Tool::Stone, Thing::Rock) => script(
            "Камнем по скале — бац!",
            "Отлетел кусок, тонкий такой…",
            "А край — палец порезать можно!",
            "Камнем о скалу — и острый скол",
        ),
        Truth::Burns(Fuel::Clay) => {
            script("Ком глины попал в огонь…", "Остыл, стучу по нему…", "А он как камень!", "Глина в огне каменеет")
        }
        Truth::FatBurns => script(
            "Жирный плод — и в огонь…",
            "А он как вспыхнет!",
            "Чуть брови не сгорели!",
            "Жирное в огне вспыхивает",
        ),
        Truth::Press => script(
            "Камнем по жирному плоду…",
            "А из-под камня — течёт!",
            "Скользкое, золотое…",
            "Жирное под камнем даёт масло",
        ),
        Truth::Sprouts => script(
            "Плод остался в земле…",
            "Иду мимо, а там росток!",
            "Сам, никто его не звал!",
            "Зарой плод — вырастет новый",
        ),
        Truth::Compost => script(
            "Гниль — в землю, и забыть…",
            "А земля там потемнела!",
            "Рыхлая, чёрная…",
            "От гнили земля только лучше",
        ),
        Truth::ClayCool => script(
            "Копаю глину, всё глубже…",
            "А она холодная, как ручей!",
            "Руки так и стынут…",
            "В глубине глина всегда холодная",
        ),
        Truth::SmokeKeeps => script(
            "Дым стоял над запасом…",
            "Мухи — врассыпную!",
            "А еда лежит, как свежая…",
            "Под дымом еда лежит дольше",
        ),
        Truth::Foams => script(
            "Похлёбка стояла, стояла…",
            "Вся в пене! Вылить жалко…",
            "Глоток — и так весело!",
            "Сладкое с пеной веселит",
        ),
        Truth::Softens => {
            script("Плод — хоть камнем бей…", "Полежал в воде…", "И стал мягкий!", "Твёрдое в воде размокает")
        }
        Truth::Leaches => {
            script("Горький был — не проглотить…", "Полежал в воде, пробую…", "А горечь-то ушла!", "Вода уносит горечь")
        }
        Truth::SuppleFiber => script(
            "Вью, а сухая ломается…",
            "Полежала трава в воде…",
            "И верёвка вьётся сама!",
            "Мокрая трава вьётся легко",
        ),
        Truth::SuppleBark => {
            script("Гну кору — а она трещит…", "Полежала кора в воде…", "Согнулась! Вышел короб!", "Мокрая кора гнётся")
        }
        Truth::Casts => script(
            "Металл потёк прямо в ямку…",
            "Остыл, достаю…",
            "Вышел точь-в-точь, как ямка!",
            "Какая ямка, такая и вещь",
        ),
        Truth::Rings => script(
            "Отливка вышла пустая внутри…",
            "Беру её, а она — дзинь!",
            "Ещё раз — опять дзинь!",
            "Пустое внутри звенит",
        ),
        Truth::BeastSenses => script(
            "Зверёк сидел себе, грыз…",
            "Вдруг замер — и шмыг в нору!",
            "Смотрю: а там тень идёт!",
            "Зверёк спрятался — жди тень",
        ),
        Truth::BeastHoards => script(
            "Гляжу: зверёк роет ямку…",
            "Плод туда — и закопал!",
            "Притоптал и убежал…",
            "Еду можно прятать в землю",
        ),
        Truth::BeastTastes => script(
            "Зверёк плод нашёл, жуёт…",
            "А это тот же, что ем и я!",
            "Щёки набил и доволен…",
            "Что ест зверёк, то и нам можно",
        ),
        Truth::BeastOwnGut => script(
            "Зверёк ел — и я попробую…",
            "Он-то скачет, а мне худо!",
            "Лежу и думаю: зря…",
            "Живот у зверька не наш",
        ),
        Truth::BeastSteals => script(
            "Сижу у запаса, всё тихо…",
            "Лапка — хвать плод!",
            "И бежать, только хвост мелькнул!",
            "Еду на виду таскают",
        ),
        Truth::RooterBristles => script(
            "Подхожу, а он рыло опустил…",
            "Щетина дыбом! Я стою…",
            "И кувырком в траву!",
            "Щетина дыбом — отходи",
        ),
        Truth::RooterRot => script(
            "Чую, кто-то сопит у кучи…",
            "А он роется в гнили!",
            "Чавкает, всё рыло в плесени…",
            "На гнилое он и приходит",
        ),
        Truth::RooterFire => script(
            "Иду с факелом, а он навстречу…",
            "Увидел огонь — и встал!",
            "Хрюкнул и бежать!",
            "Огнём его и гнать",
        ),
        Truth::RooterDin => {
            script("Роет себе, никого не слышит…", "Вдруг как загремит!", "Только комья полетели!", "Шума он боится")
        }
        Truth::RooterFinds => script(
            "Рыл он, рыл на одном месте…",
            "Думаю: чего ему там?",
            "А он — раз, и вырыл плод!",
            "Где роет, там что-то есть",
        ),
        Truth::BaldItches => script(
            "Облез он, плешь на боку…",
            "Рукой его тронешь — и ничего…",
            "А потом кольцо красное, и чешется!",
            "Плешивого не трогать",
        ),
        Truth::RotBalds => script(
            "Смотрю: опять он в гнили…",
            "А бок-то голый, красный!",
            "Чем больше роется, тем плешивее…",
            "Это он от гнилого облез",
        ),
        Truth::LooseGrows => script(
            "Изрыл всё, одна грязь…",
            "Прихожу потом — а там трава!",
            "Гуще, чем кругом!",
            "На рыхлой земле растёт лучше",
        ),
        Truth::Wattle => script(
            "Воткнули жерди вокруг грядки…",
            "Он пришёл, рылом тык!",
            "Обошёл кругом и ушёл…",
            "За плетнём грядка цела",
        ),
        Truth::BellGuards => script(
            "Бубенец висел себе, висел…",
            "Вдруг — дзинь!",
            "А это мимо двора кто-то идёт!",
            "Бубенец выдаёт, кто идёт мимо",
        ),
        _ => return None,
    })
}

impl World {
    /// Урок будничного рассказа одному слушателю: какой плод на вкус или как делать не надо. Был ли он новым.
    pub(crate) fn heed_story(&mut self, i: usize, j: usize, what: Outcome) -> bool {
        match what {
            Outcome::Bite(food, _) => {
                let own = self.settlers[i].belief(food).copied().filter(|b| b.told_by.is_none());
                let Some(news) = own.filter(|b| self.settlers[j].convinced_by(b)) else { return false };
                self.teach(i, j, news);
                true
            }
            Outcome::Flop(aspect, choice) => {
                let s = &self.settlers[j];
                if s.has_flubbed(aspect, choice) {
                    self.settlers[j].speech = Some(("И у меня так было!", self.tick + 60));
                    return false;
                }
                if s.knows_how(aspect) || s.knacks.iter().any(|k| k.aspect == aspect && k.choice == choice) {
                    return false;
                }
                let (teacher, name, now) = (self.settlers[i].id, self.settlers[i].name, self.tick);
                let pupil = s.name;
                self.settlers[j].retain(aspect, choice, Source::Told(teacher), now, false);
                self.stats.taught += 1;
                self.log(format!("{name} и {pupil}, о ремесле: {}: не {}", aspect.label(), aspect.way(choice).0));
                true
            }
            // О смирном звере послушали — и сами смотрят на него добрее.
            Outcome::Scratched => {
                self.settlers[j].regard_rooter(0.2);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evening::Evening;
    use crate::fruit::{Fruit, Size, State};
    use crate::tale::tests::{fireside, offers, tell};
    use crate::{Goal, Kind};

    fn evening(world: &mut World) {
        world.yard.evening = Some(Evening { since: world.tick, until: world.tick + 5_000, came: vec![] });
    }

    /// Плод, о котором есть что рассказать.
    fn notable(world: &World, wrong: bool) -> Food {
        let fits = |f: &Food| {
            let s = world.savour(*f);
            bad(s) == wrong && s.edible && s.taste.abs() > NOTABLE
        };
        Kind::all().map(Food::raw).find(fits).unwrap()
    }

    #[test]
    fn everyday_stories_wait_for_the_evening_and_yield_to_the_grave() {
        let mut world = fireside(Outcome::Torn);
        world.settlers[0].tales.clear();
        world.live_through(0, Outcome::Crack);
        assert_eq!(offers(&world, 0), None, "посреди дел о горшке не рассказывают");
        evening(&mut world);
        assert_eq!(offers(&world, 0), Some(Goal::Tale(world.settlers[0].id)));
        world.settlers[0].tales.clear();
        world.live_through(0, Outcome::Torn);
        world.live_through(0, Outcome::Crack);
        assert!(tell(&mut world, &[1, 2]));
        assert_eq!((world.stats.ordeals, world.stats.mishaps), (1, 0), "сперва о хватке");
        world.tick += 200;
        assert!(tell(&mut world, &[1, 2]));
        assert_eq!((world.stats.ordeals, world.stats.mishaps), (1, 1));
    }

    #[test]
    fn a_story_of_a_fruit_teaches_its_taste() {
        for wrong in [false, true] {
            let mut world = fireside(Outcome::Crack);
            let food = notable(&world, wrong);
            world.settlers.iter_mut().for_each(|s| s.lore.clear());
            world.settlers[0].tales.clear();
            world.ingest(0, crate::Item::Fruit(Fruit { kind: food.kind, size: Size::Plain, state: State::Fresh }));
            assert_eq!(world.settlers[0].tales.last().map(|t| t.what), Some(Outcome::Bite(food, !wrong)));
            evening(&mut world);
            assert!(tell(&mut world, &[1, 2]));
            assert!(world.settlers[1..].iter().all(|s| s.belief(food).is_some_and(|b| b.told_by.is_some())));
            assert_eq!((world.stats.finds, world.stats.mishaps), (!wrong as u32, wrong as u32));
        }
    }

    #[test]
    fn who_heard_of_a_failure_will_not_repeat_it() {
        let mut world = fireside(Outcome::Crack);
        world.settlers[0].tales.clear();
        world.settlers.iter_mut().for_each(|s| s.knacks.clear());
        let now = world.tick;
        world.settlers[2].retain(Aspect::Edge, 2, Source::Seen, now, true);
        world.live_through(0, Outcome::Flop(Aspect::Edge, 2));
        evening(&mut world);
        assert!(tell(&mut world, &[1, 2]));
        let k = world.settlers[1].knacks[0];
        assert_eq!((k.aspect, k.choice, k.from), (Aspect::Edge, 2, Source::Told(world.settlers[0].id)));
        assert_eq!(world.settlers[2].speech.map(|s| s.0), Some("И у меня так было!"));
        assert_eq!(world.stats.morals, 1);
    }

    #[test]
    fn who_stood_near_has_seen_it_all() {
        let mut world = fireside(Outcome::Crack);
        world.settlers[0].tales.clear();
        world.settlers[2].pos = crate::Hex::new(9, 0);
        world.live_openly(0, Outcome::Crack);
        assert_eq!(world.settlers[0].tales[0].heard, [world.settlers[1].id]);
    }

    #[test]
    fn a_sore_belly_is_told_of_only_when_it_is_well_again() {
        let mut world = fireside(Outcome::Crack);
        world.settlers[0].tales.clear();
        evening(&mut world);
        world.fall_sick(0, true);
        assert_eq!(offers(&world, 0), None);
        world.settlers[0].gut = 0.0;
        assert!(offers(&world, 0).is_some());
    }

    #[test]
    fn every_line_fits_the_bubble() {
        let world = World::new(3);
        let ways = Aspect::ALL.into_iter().flat_map(|a| [flop_script(a, 1), flop_script(a, 2)]);
        let foods = Kind::all().flat_map(|k| Prep::ALL.map(|prep| world.bite_script(Food { kind: k, prep })));
        let finds = Truth::VITAL.into_iter().filter_map(find_script);
        for s in ways.chain(foods).chain(finds).chain([CRACK, CUT, gripe_script(true), gripe_script(false)]) {
            for line in s.lines.into_iter().chain([s.insight]) {
                assert!(line.chars().count() <= 34, "{line}");
            }
        }
    }
}
