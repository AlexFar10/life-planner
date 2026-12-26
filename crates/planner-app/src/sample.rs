//! Sample data for the UI tests and for the pictures in the README: a kitchen, a balcony garden, a course, a few
//! trips. In the language of the interface; the tests run in Romanian.

use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::{Datelike, Duration, NaiveDate};
use planner_core::{
    AttachmentKind, AttachmentTarget, Engine, IdeaState, LinkKind, NewNote, NotePatch, ReportCategory, Result, Source,
    TaskPatch,
};

use crate::i18n::{lang, Lang};

/// The text in the language of the interface.
fn say(ro: &'static str, en: &'static str) -> &'static str {
    match lang() {
        Lang::Ro => ro,
        Lang::En => en,
    }
}

/// A clock the seeding code moves around; afterwards it stands still at "today".
#[derive(Clone)]
struct SeedClock(Arc<Mutex<String>>);

impl SeedClock {
    fn set(&self, day: NaiveDate) {
        *self.0.lock().unwrap() = format!("{}T09:00:00Z", day.format("%Y-%m-%d"));
    }
}

/// Creates the database at `path` (`None` = in memory) and fills it with sample data dated around `today`.
pub fn open(path: Option<&Path>, today: NaiveDate) -> Result<Engine> {
    let clock = SeedClock(Arc::new(Mutex::new(String::new())));
    clock.set(today - Duration::days(60));
    let shared = clock.clone();
    let now = Arc::new(move || shared.0.lock().unwrap().clone());
    let engine = seed(Engine::open_with_clock(path, now)?, &clock, today)?;
    clock.set(today);
    Ok(engine)
}

fn seed(mut e: Engine, clock: &SeedClock, today: NaiveDate) -> Result<Engine> {
    let ago = |days: i64| today - Duration::days(days);
    let ahead = |days: i64| today + Duration::days(days);

    // The days until the coming Monday (a week when today is one), so the list shows "luni" most days.
    let to_monday = match today.weekday().num_days_from_monday() {
        0 => 7,
        n => 7 - i64::from(n),
    };

    // An idea nobody has touched for a long time: it shows as stale on "Azi".
    clock.set(ago(45));
    let course = e.add_idea(
        None,
        say("Curs de fotografie", "Photography course"),
        say(
            "Să fac poze bune și la lumină slabă.",
            "Take good photos in low light too.",
        ),
    )?;
    e.set_next_step(
        &course.id,
        say("Compară două cursuri și alege unul", "Compare two courses and pick one"),
    )?;

    // Ideas.
    clock.set(ago(40));
    let kitchen = e.add_idea(
        None,
        say("Renovarea bucătăriei", "Kitchen renovation"),
        say(
            "Mobilă nouă, blat și electrocasnice, gata până la sărbători.",
            "New furniture, worktop and appliances, done before the holidays.",
        ),
    )?;
    let furniture = e.add_idea(
        Some(&kitchen.id),
        say("Mobilă la comandă", "Custom furniture"),
        say(
            "Dulapuri, blat și sertare, de la un singur atelier.",
            "Cabinets, worktop and drawers, all from one workshop.",
        ),
    )?;
    let cabinets = e.add_idea(Some(&furniture.id), say("Dulapuri suspendate", "Wall cabinets"), "")?;
    let worktop = e.add_idea(Some(&furniture.id), say("Blat și chiuvetă", "Worktop and sink"), "")?;
    let budget = e.add_idea(Some(&kitchen.id), say("Buget", "Budget"), "")?;
    clock.set(ago(35));
    let garden = e.add_idea(
        None,
        say("Grădina de pe balcon", "Balcony garden"),
        say(
            "Legume și flori în ghivece, pe un balcon însorit.",
            "Vegetables and flowers in pots, on a sunny balcony.",
        ),
    )?;
    let vegetables = e.add_idea(Some(&garden.id), say("Legume", "Vegetables"), "")?;
    let flowers = e.add_idea(Some(&garden.id), say("Flori", "Flowers"), "")?;
    let cherry = e.add_idea(Some(&vegetables.id), say("Roșii cherry", "Cherry tomatoes"), "")?;
    clock.set(ago(32));
    let blog = e.add_idea(
        None,
        say("Blog de călătorii", "Travel blog"),
        say(
            "Povești scurte, cu o hartă la fiecare.",
            "Short stories, each with a map.",
        ),
    )?;
    e.set_state(&blog.id, IdeaState::Paused)?;
    e.set_next_step(
        &blog.id,
        say("Reia după vacanța de vară", "Pick it up again after the summer holiday"),
    )?;
    // The same budget also covers the garden.
    e.link_idea_parent(&budget.id, &garden.id)?;
    e.set_state(&budget.id, IdeaState::Paused)?;

    clock.set(ago(3));
    e.set_next_step(
        &furniture.id,
        say(
            "Cere a treia ofertă și compară prețurile",
            "Get a third quote and compare the prices",
        ),
    )?;
    e.set_next_step(
        &kitchen.id,
        say("Alege culoarea dulapurilor", "Choose the colour of the cabinets"),
    )?;
    e.set_next_step(&cherry.id, say("Cumpără ghivece mai mari", "Buy bigger pots"))?;

    let note = |label: &str, title: &str, body: &str, date: NaiveDate, ideas: &[&str]| NewNote {
        title: title.to_string(),
        body: body.to_string(),
        date: Some(date),
        idea_ids: ideas.iter().map(|i| i.to_string()).collect(),
        labels: Some(label.to_string()).into_iter().filter(|l| !l.is_empty()).collect(),
    };

    // Dated notes.
    for (idea, days, title, body) in [
        (
            &cabinets,
            20,
            say("Am măsurat peretele de la geam", "Measured the wall by the window"),
            "",
        ),
        (
            &cabinets,
            12,
            say("Dulapuri până în tavan", "Cabinets up to the ceiling"),
            say(
                "Decizie: nu pierdem spațiul de sus.",
                "Decision: no space wasted at the top.",
            ),
        ),
        (
            &worktop,
            6,
            say("Cuarțul se curăță cel mai ușor", "Quartz is the easiest to clean"),
            say("Am încercat trei mostre acasă.", "Tried three samples at home."),
        ),
        (
            &worktop,
            2,
            say("Lipsesc măsurile pentru chiuvetă", "The size of the sink is missing"),
            say("De cerut de la magazin.", "Ask the shop."),
        ),
        (
            &furniture,
            4,
            say("Prima ofertă de la atelier", "First quote from the workshop"),
            say(
                "Cu montaj inclus, gata în șase săptămâni.",
                "Fitting included, ready in six weeks.",
            ),
        ),
        (
            &cherry,
            9,
            say("Rămân la ghivece, nu la jardiniere", "Pots, not planters"),
            say(
                "Decizie: le pot muta când e prea cald.",
                "Decision: they can be moved when it gets too hot.",
            ),
        ),
        (
            &flowers,
            25,
            say("Am primit semințe de la vecina", "Got seeds from the neighbour"),
            "",
        ),
    ] {
        clock.set(ago(days));
        let entry = e.create_note(note(
            if body.starts_with(say("Decizie", "Decision")) {
                say("decizie", "decision")
            } else {
                ""
            },
            title,
            body,
            ago(days),
            &[&idea.id],
        ))?;
        if days == 25 {
            let patch = NotePatch {
                report_category: Some(Some(ReportCategory::Teaching)),
                ..Default::default()
            };
            e.update_note(&entry.id, patch)?;
        }
    }

    // Experiments.
    clock.set(ago(8));
    let exp = e.create_note(note(
        say("experiment", "experiment"),
        say("Pământ de flori contra compost", "Potting soil vs compost"),
        say("Compostul câștigă, dar cere apă mai des.\n\n| Amestec | Înălțime | Roșii |\n|---|---|---|\n| Pământ de flori | 62 cm | 18 |\n| Compost | 81 cm | 31 |\n\n## Cum am făcut\nȘase ghivece, trei de fiecare fel, același soare.", "Compost wins, but it needs water more often.\n\n| Mix | Height | Tomatoes |\n|---|---|---|\n| Potting soil | 62 cm | 18 |\n| Compost | 81 cm | 31 |\n\n## How\nSix pots, three of each, the same sun."),
        ago(8),
        &[&cherry.id],
    ))?;
    e.add_attachment(
        AttachmentTarget::Note,
        &exp.id,
        AttachmentKind::Link,
        say("Poze din fiecare săptămână", "Photos from every week"),
        "https://example.org/photos",
    )?;
    clock.set(ago(2));
    e.create_note(note(
        say("experiment", "experiment"),
        say("Același test în ghivece mici", "The same test in small pots"),
        say(
            "Compostul ar trebui să câștige și aici.\n\n## Cum am făcut\nPatru ghivece de doi litri.",
            "Compost should win here too.\n\n## How\nFour two-litre pots.",
        ),
        ago(2),
        &[&cherry.id],
    ))?;

    // Attachments: a link, and a file that is no longer on the disk.
    clock.set(ago(3));
    e.add_attachment(
        AttachmentTarget::Idea,
        &furniture.id,
        AttachmentKind::Link,
        say("Planul bucătăriei", "Floor plan"),
        "https://example.org/floor-plan",
    )?;
    e.add_attachment(
        AttachmentTarget::Idea,
        &furniture.id,
        AttachmentKind::File,
        say("Măsurători.csv", "Measurements.csv"),
        if cfg!(windows) {
            r"C:\nu\exista\masuratori.csv"
        } else {
            "/nu/exista/masuratori.csv"
        },
    )?;

    // Tasks (some late, some soon, one done).
    clock.set(ago(8));
    let reply = e.add_task(
        say("Confirmă data montajului", "Confirm the fitting date"),
        &[&kitchen.id],
        Some(ago(2)),
        None,
    )?;
    let about = |text: &str| TaskPatch {
        description: Some(text.to_string()),
        ..Default::default()
    };
    e.update_task(
        &reply.id,
        about(say(
            "Atelierul așteaptă un răspuns.",
            "The workshop is waiting for an answer.",
        )),
    )?;
    let run = e.add_task(
        say("Comandă mostre de blat", "Order worktop samples"),
        &[&worktop.id],
        Some(ahead(1)),
        Some("https://example.org/samples/12"),
    )?;
    e.update_task(
        &run.id,
        about(say(
            "Cuarț și lemn, câte două culori.",
            "Quartz and wood, two colours of each.",
        )),
    )?;
    e.add_task(
        say("Mută răsadurile afară", "Move the seedlings outside"),
        &[&cherry.id, &vegetables.id],
        Some(ahead(3)),
        None,
    )?;
    e.add_task(
        say("Reînnoiește pașaportul", "Renew the passport"),
        &[],
        Some(ahead(12)),
        None,
    )?;
    e.add_task(
        say("Golește dulapurile vechi", "Empty the old cabinets"),
        &[&kitchen.id],
        Some(today + Duration::days(to_monday)),
        None,
    )?;
    e.add_task(
        say("Strânge chitanțele", "Gather the receipts"),
        &[&budget.id],
        None,
        None,
    )?;
    e.add_task(
        say("Verifică garanția cuptorului", "Check the warranty of the oven"),
        &[&budget.id],
        None,
        None,
    )?;
    let finished = e.add_task(
        say("Fă lista de cheltuieli", "Make the list of expenses"),
        &[&budget.id],
        Some(ago(10)),
        None,
    )?;
    clock.set(ago(5));
    e.complete_task(&finished.id)?;
    e.update_task(
        &finished.id,
        planner_core::TaskPatch {
            report_category: Some(Some(planner_core::ReportCategory::Research)),
            ..Default::default()
        },
    )?;

    // Articles.
    for (days, title, body, ideas) in [
        (30, say("Calendar de plantare", "Planting calendar"), say("Revista de grădinărit, mai\n\n## Pe scurt\nRoșiile ies afară după jumătatea lui mai.", "Gardening magazine, May\n\n## In short\nTomatoes go outside after the middle of May."), vec![&vegetables.id, &cherry.id]),
        (25, say("Ghid pentru balcoane însorite", "A guide to sunny balconies"), say("Capitolul despre udat\nDe citit", "The chapter on watering\nTo read"), vec![&garden.id, &flowers.id]),
        (22, say("Cum alegi balamalele", "How to choose hinges"), say("De la un forum de tâmplărie\nDe citit", "From a woodworking forum\nTo read"), vec![&cabinets.id]),
        (22, say("Un articol încă nelegat", "An article not linked yet"), say("Din ziarul de duminică", "From the Sunday paper"), vec![]),
        (
            18,
            say("Roșii în ghiveci, pas cu pas", "Tomatoes in pots, step by step"),
            say("Link: https://example.org/tomatoes\n\n## Pe scurt\nUn ghiveci de zece litri pentru fiecare plantă, udat dimineața.\n\n## Ce îmi folosește\nTabelul cu soiuri pentru balcon.", "Link: https://example.org/tomatoes\n\n## In short\nA ten-litre pot for each plant, watered in the morning.\n\n## What I can use\nThe table of balcony varieties."),
            vec![&cherry.id, &vegetables.id],
        ),
        (
            9,
            say("Bucătării mici: zece planuri care folosesc fiecare colț", "Small kitchens: ten layouts that use every corner"),
            say("## Pe scurt\nPlanul în L lasă cel mai mult loc de lucru.", "## In short\nThe L-shaped layout leaves the most room to work."),
            vec![&kitchen.id, &budget.id],
        ),
    ] {
        clock.set(ago(days));
        let ideas: Vec<&str> = ideas.into_iter().map(String::as_str).collect();
        e.create_note(note(say("articol", "article"), title, body, ago(days), &ideas))?;
    }

    clock.set(ago(8));
    e.add_trip(
        say("Festival de jazz la Viena", "Jazz festival in Vienna"),
        Some(ahead(30)),
        Some(ahead(33)),
        Some(ahead(5)),
        say("bilete la preț redus", "early-bird tickets"),
    )?;
    let lisbon = e.add_trip(
        say("Weekend la Lisabona", "Weekend in Lisbon"),
        Some(ahead(75)),
        Some(ahead(76)),
        Some(ahead(40)),
        say("rezervarea zborului", "booking the flight"),
    )?;
    e.update_trip(
        &lisbon.id,
        planner_core::TripPatch {
            notes: Some(
                say("## Acte și intrare\n- Buletinul este de ajuns (Schengen).\n\n## Transport\n- Zbor direct, apoi metrou de la aeroport.\n\n## Bani\n- Card acceptat peste tot; puțini bani cash.", "## Papers\n- An ID card is enough (Schengen).\n\n## Transport\n- Direct flight, then the metro from the airport.\n\n## Money\n- Cards work everywhere; a little cash.")
                    .to_string(),
            ),
            ..Default::default()
        },
    )?;
    e.add_trip_cost(&lisbon.id, say("Zbor", "Flight"), 15000, "EUR")?;
    e.add_trip_cost(&lisbon.id, say("Cazare", "Hotel"), 21050, "EUR")?;
    e.add_trip_cost(&lisbon.id, say("Transport local", "Local transport"), 8000, "RON")?;
    e.add_trip_prep(&lisbon.id, say("Rezervă cazarea", "Book the hotel"))?;
    let ready = e.add_trip_prep(&lisbon.id, say("Fă asigurarea de călătorie", "Get travel insurance"))?;
    e.toggle_trip_prep(&ready.id)?;
    e.add_trip_prep(&lisbon.id, say("Descarcă hărțile", "Download the maps"))?;

    // A note that mentions an idea by title becomes linked to it.
    clock.set(ago(7));
    e.add_note(
        say("Discuția cu meșterul", "Talk with the builder"),
        say(
            "Despre [[Renovarea bucătăriei]]: să decidem ce păstrăm din mobila veche.",
            "About [[Kitchen renovation]]: decide what to keep of the old furniture.",
        ),
    )?;
    clock.set(ago(5));
    let summer = e.add_note(
        say("Idei pentru vara asta", "Ideas for this summer"),
        say("# Planul de vară\n\nPunct de plecare: [[Roșii în ghiveci, pas cu pas]], cu **mai mult soare** decât anul trecut.\n\n- de comparat cu [[Grădina de pe balcon]]\n- de cumpărat pământ după montaj\n- sursa: [ghidul](https://example.org/tomatoes)\n\nUn gând *neterminat*: merg și căpșunile?\n\n## Rezultate\n\n| Soi | Kilograme | Zile |\n|---|---|---|\n| Roșii mari | 1,8 | 80 |\n| Roșii cherry | **3,1** | 65 |\n\n> de încercat și în ghivece mai mari", "# Summer plan\n\nStarting point: [[Tomatoes in pots, step by step]], with **more sun** than last year.\n\n- compare with [[Balcony garden]]\n- buy soil after the fitting\n- source: [the guide](https://example.org/tomatoes)\n\nAn *unfinished* thought: would strawberries work too?\n\n## Results\n\n| Variety | Kilograms | Days |\n|---|---|---|\n| Beefsteak | 1.8 | 80 |\n| Cherry | **3.1** | 65 |\n\n> try bigger pots as well"),
    )?;
    // Links to tasks are made by hand (`[[title]]` only finds ideas and notes).
    e.link_note(&summer.id, LinkKind::Task, &reply.id)?;
    clock.set(ago(2));
    e.add_note(
        say("Lista pentru magazin", "Shopping list"),
        say(
            "Șuruburi, silicon, bandă. Nimic legat încă.",
            "Screws, silicone, tape. Nothing linked yet.",
        ),
    )?;

    // What the assistant added.
    clock.set(ago(1));
    let mut e = e.with_source(Source::Assistant);
    e.create_note(note(
        "",
        say("Cuarțul e mai ieftin la comandă", "Quartz is cheaper made to order"),
        say(
            "De verificat la al doilea atelier.",
            "To check with the second workshop.",
        ),
        ago(1),
        &[&furniture.id],
    ))?;
    e.add_idea(
        Some(&furniture.id),
        say("Sertare cu închidere lentă", "Soft-close drawers"),
        say(
            "Propus: la același atelier, cu un preț separat.",
            "Suggested: from the same workshop, priced separately.",
        ),
    )?;
    e.add_task(
        say("Sună la al doilea atelier", "Call the second workshop"),
        &[&furniture.id],
        Some(ahead(5)),
        None,
    )?;
    e.create_note(note(
        say("articol", "article"),
        say("Cum compari ofertele de mobilă", "How to compare furniture quotes"),
        say(
            "Blogul unui tâmplar\n\n## Pe scurt\nCere prețul pe fiecare piesă, nu doar totalul.",
            "A carpenter's blog\n\n## In short\nAsk for the price of each piece, not only the total.",
        ),
        ago(1),
        &[&furniture.id],
    ))?;
    e.add_note(
        say(
            "Rezumat: ce crește bine la soare",
            "Summary: what grows well in the sun",
        ),
        say(
            "Roșii, ardei și busuioc. Vezi [[Grădina de pe balcon]].",
            "Tomatoes, peppers and basil. See [[Balcony garden]].",
        ),
    )?;
    let dolomites = e.add_trip(
        say("Drumeție în Dolomiți", "Hiking in the Dolomites"),
        Some(ahead(100)),
        Some(ahead(104)),
        Some(ahead(60)),
        say("rezervarea cabanei", "booking the hut"),
    )?;
    e.update_trip(
        &dolomites.id,
        planner_core::TripPatch {
            report_category: Some(Some(planner_core::ReportCategory::Conference)),
            ..Default::default()
        },
    )?;
    e.add_trip_cost(&dolomites.id, say("Zbor", "Flight"), 30000, "EUR")?;
    e.add_trip_prep(&dolomites.id, say("Cumpără bocanci", "Buy hiking boots"))?;
    let e = e.with_source(Source::User);

    Ok(e)
}
