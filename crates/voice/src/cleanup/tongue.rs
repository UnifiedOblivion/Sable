//! The words the check of a cleanup has to know in each language.
//!
//! Only words that may come or go, or that turn, limit or correct what is
//! said, stand here. Every other word carries a point and has to stay, so a
//! word that is missing from a list makes the check stricter and never lets
//! a change through. The lists are plain text: they cost nothing until a
//! model's answer is checked, and are looked up from a map made for that one
//! check.
use std::collections::HashMap;

/// One language. Lists are words with spaces between them, or phrases with a
/// `|` between them. A phrase is written as [`super::guard`] splits it: at
/// spaces and hyphens, and in French and Italian at the apostrophe.
pub(super) struct Tongue {
    pub code: &'static str,
    /// Words other languages here do not use. They settle the language.
    marks: &'static str,
    /// Letters that hint at it.
    letters: &'static str,
    /// Sounds. They are taken out of both texts before anything is compared.
    fillers: &'static str,
    /// Words that build a sentence. They may come and go.
    glue: &'static str,
    /// Words that may go and never come: what is said for its sound.
    drops: &'static str,
    /// The same in several words.
    tics: &'static str,
    /// May go only where they stand apart: "right, so", "yeah, the heater".
    asides: &'static str,
    /// Words that turn or limit what is said, by what they do.
    kinds: &'static [(&'static str, &'static str)],
    /// Who is meant. Words of one entry are the same person.
    persons: &'static str,
    /// Words that may change their form and never for one of another entry.
    groups: &'static [&'static str],
    /// Words that say where something goes, one family an entry.
    preps: &'static str,
    /// Spoken forms and what they stand for.
    alias: &'static str,
    /// What takes a word back: two together or one that means nothing else,
    /// one that can mean something else, and one that takes back a sentence.
    strong: &'static str,
    weak: &'static str,
    scratch: &'static str,
    /// After a correction these make it a further thing: "Tuesday too".
    adding: &'static str,
    /// Empty where the point around them is made elsewhere: "the reason it
    /// fails, it only fails when", "every single one".
    hollow: &'static str,
    /// Endings that make no other word of a word.
    endings: &'static str,
    /// Number words with their values. `*` multiplies what stands before it.
    numbers: &'static str,
    /// Words for one that are as often an article or a pronoun.
    ones: &'static str,
    /// Parts of number words that are written as one word.
    parts: &'static str,
    /// Whether "vierhundertfünfzig" is one word.
    compounds: bool,
    joiners: &'static str,
    ordinals: &'static str,
    /// Endings an ordinal takes, on a number word or on an ordinal's root.
    ordinal_endings: &'static str,
    /// "Half past three": before the hour, or after it. A negative value is
    /// that many minutes to the hour.
    clock_before: &'static str,
    clock_after: &'static str,
    /// "Two point five".
    points: &'static str,
    /// A comma or a period groups thousands.
    pub group: char,
    /// A space does, too.
    pub spaced: bool,
    /// Words split at the apostrophe: "l'avion", "dell'hotel".
    pub elides: bool,
    /// The verb alone says who is meant, so another form is another person.
    pub bare_verbs: bool,
}

/// A language none of the lists fits. Every word then carries a point.
const NONE: Tongue = Tongue {
    code: "",
    marks: "",
    letters: "",
    fillers: "",
    glue: "",
    drops: "",
    tics: "",
    asides: "",
    kinds: &[],
    persons: "",
    groups: &[],
    preps: "",
    alias: "",
    strong: "",
    weak: "",
    scratch: "",
    adding: "",
    hollow: "",
    endings: "",
    numbers: "",
    ones: "",
    parts: "",
    compounds: false,
    joiners: "",
    ordinals: "",
    ordinal_endings: "",
    clock_before: "",
    clock_after: "",
    points: "",
    group: ',',
    spaced: false,
    elides: false,
    bare_verbs: true,
};

const ENGLISH: Tongue = Tongue {
    code: "en",
    marks: "the and you this with have they would should because please what it's i'm i'll don't can't that's from are your of which were been their there we're we've let's doesn't didn't",
    letters: "",
    fillers: "um umm uh uhh uhm er erm ah ahh hmm hm mm",
    glue: "a an the and that which who whom is are am was were be been being has have had having do does did doing of in on at to for by as it its this these those they them their theirs there so but s us one ones oclock",
    drops: "oh well okay ok really actually basically literally honestly obviously totally very quite just like kind sort then anyway got hey",
    tics: "you know|i mean|you see|kind of|sort of|or something|or whatever|and stuff|or something like that|you know what i mean|if you know what i mean|let me see|let us see",
    asides: "yeah yep yes right sure now listen look alright",
    kinds: &[
        ("not", "not no none nothing nobody neither nor nowhere"),
        ("never", "never"),
        ("without", "without"),
        ("unless", "unless"),
        ("except", "except"),
        ("only", "only"),
        ("until", "until till"),
        ("before", "before"),
        ("after", "after"),
        ("if", "if whether"),
        ("must", "must"),
        ("maybe", "might may maybe perhaps possibly"),
        ("probably", "probably likely"),
        ("think", "think guess suppose believe"),
        ("can", "can could"),
        ("should", "should ought"),
        ("will", "will shall"),
        ("would", "would"),
    ],
    persons: "i me my mine myself|you your yours yourself|he him his himself|she her hers herself|we us our ours ourselves",
    groups: &["is are am|was were", "has have|had", "do does|did", "to|from", "on|off", "in|out"],
    preps: "to|from|for|with|without|about|against|under|over|into|behind",
    alias: "gonna=going to|wanna=want to|gotta=got to|kinda=kind of|sorta=sort of|cuz=because|'cause=because|'em=them|per cent=%|cannot=can not|o'clock=oclock|quarter after=quarter past|yeah=yeah",
    strong: "no wait|no sorry|no actually|no make that|wait no|sorry no|make that|or rather|i meant|hang on|hold on|oh no wait",
    weak: "no|sorry|actually|rather|wait|correction|i mean",
    scratch: "scratch that|strike that|no scratch that",
    adding: "too also another more again both plus extra additional else",
    hollow: "reason thing point problem question single every whole entire all",
    endings: "",
    numbers: "zero=0 one=1 two=2 three=3 four=4 five=5 six=6 seven=7 eight=8 nine=9 ten=10 eleven=11 twelve=12 thirteen=13 fourteen=14 fifteen=15 sixteen=16 seventeen=17 eighteen=18 nineteen=19 twenty=20 thirty=30 forty=40 fifty=50 sixty=60 seventy=70 eighty=80 ninety=90 hundred=*100 thousand=*1000 million=*1000000 billion=*1000000000",
    ones: "one",
    parts: "",
    compounds: false,
    joiners: "and",
    ordinals: "first=1 second=2 third=3 fourth=4 fifth=5 sixth=6 seventh=7 eighth=8 ninth=9 tenth=10 eleventh=11 twelfth=12 thirteenth=13 fourteenth=14 fifteenth=15 sixteenth=16 seventeenth=17 eighteenth=18 nineteenth=19 twentieth=20 thirtieth=30",
    ordinal_endings: "",
    clock_before: "half past=30|quarter past=15|quarter to=-15|half=30",
    clock_after: "",
    points: "point dot",
    group: ',',
    spaced: false,
    elides: false,
    bare_verbs: false,
};

const GERMAN: Tongue = Tongue {
    code: "de",
    marks: "ich und nicht wir eine einen einem einer für wenn weil heute uhr haben sind kann auch aber noch geht ihn ihm der das ist mit auf sie bitte dass den dem sich oder schon kannst muss zum zur vom beim nur bis mir dir mich im aus gegen vor nach werden wurde alle sehr ein",
    letters: "äöüß",
    fillers: "äh ähm öh öhm hm hmm mhm ehm",
    glue: "der die das den dem des ein eine einen einem einer eines und dass ist sind bin bist sei war waren habe hast hat haben hatte hatten es sich zu im am an in auf bei beim um zum zur von vom als da dann aber denn welche welcher welches dieser diese dieses diesen diesem uhr dort",
    drops: "tja na naja ja halt eben eigentlich sozusagen quasi einfach irgendwie also mal doch echt wirklich ganz sehr ziemlich so ok okay nun gell ne eh",
    tics: "ich meine|weißt du|wissen sie|sag ich mal|sagen wir|sagen wir mal|wie gesagt|oder so|na ja|wie heißt das|wie sagt man",
    asides: "ja genau gut richtig klar moment",
    kinds: &[
        ("not", "nicht nichts kein keine keinen keinem keiner keines niemand niemanden niemandem nirgends weder"),
        ("never", "nie niemals"),
        ("without", "ohne"),
        ("except", "außer ausser ausgenommen"),
        ("only", "nur bloß lediglich"),
        ("until", "bis"),
        ("before", "bevor ehe"),
        ("after", "nachdem"),
        ("if", "wenn falls ob sofern"),
        ("must", "muss muß musst müssen müsst musste musstest mussten müsste müsstest müssten"),
        ("can", "kann kannst können könnt könnte könntest könnten darf darfst dürfen dürfte"),
        ("should", "soll sollst sollen sollte solltest sollten"),
        ("will", "werde wirst wird werden werdet"),
        ("would", "würde würdest würden"),
        ("want", "will willst wollen wollt wollte wolltest wollten möchte möchtest möchten"),
        ("maybe", "vielleicht eventuell möglicherweise"),
        ("probably", "wahrscheinlich vermutlich wohl"),
        ("think", "glaube denke schätze vermute"),
    ],
    persons: "ich mich mir mein meine meinen meinem meiner meines|du dich dir dein deine deinen deinem deiner deines|er ihm ihn sein seine seinen seinem seiner seines|sie ihr ihre ihren ihrem ihrer ihres ihnen|wir uns unser unsere unseren unserem unserer|euch euer eure euren|man",
    groups: &["ist sind bin bist|war waren", "hat haben habe hast|hatte hatten", "in im|aus"],
    preps: "von vom|zu zum zur|nach|aus|für|gegen|mit|ohne|vor|hinter|über|unter|neben|zwischen",
    alias: "hab=habe|nich=nicht|nix=nichts|is=ist|nen=einen|n=ein|nem=einem|ner=einer|gehts=geht es|gibts=gibt es|hats=hat es|wars=war es|aufs=auf das|ins=in das|ans=an das|fürs=für das|übers=über das|ums=um das|haste=hast du|kannste=kannst du|willste=willst du|biste=bist du|nochmal=noch mal|nee=nein|nö=nein",
    strong: "nein warte|warte nein|nein halt|nein moment|ach nein|nein quatsch|quatsch nein|besser gesagt|vielmehr|ich meinte|nein doch|nein entschuldigung",
    weak: "nein|quatsch|entschuldigung|entschuldige|sorry|pardon|ich meine|ich mein|halt|moment|korrektur",
    scratch: "streich das|streiche das|vergiss das|vergiss es|lösch das",
    adding: "auch ebenfalls zusätzlich noch dazu beide weitere",
    hollow: "grund problem sache frage punkt ding ganze ganzen einzelne einzelner jeder jede jedes alle",
    endings: "e en er es em n s",
    numbers: "null=0 eins=1 zwei=2 zwo=2 drei=3 vier=4 fünf=5 sechs=6 sieben=7 acht=8 neun=9 zehn=10 elf=11 zwölf=12 sechzehn=16 siebzehn=17 zwanzig=20 dreißig=30 dreissig=30 vierzig=40 fünfzig=50 sechzig=60 siebzig=70 achtzig=80 neunzig=90 hundert=*100 tausend=*1000 million=*1000000 millionen=*1000000 milliarde=*1000000000 milliarden=*1000000000",
    ones: "ein eine einen einem einer eines",
    parts: "ein=1",
    compounds: true,
    joiners: "und",
    ordinals: "erst=1 dritt=3 siebt=7 acht=8",
    ordinal_endings: "ten te ter tes tem sten ste ster stes stem en e er es em",
    clock_before: "halb=-30|viertel nach=15|viertel vor=-15|dreiviertel=-15",
    clock_after: "",
    points: "punkt komma",
    group: '.',
    spaced: false,
    elides: false,
    bare_verbs: false,
};

const DUTCH: Tongue = Tongue {
    code: "nl",
    marks: "ik het een niet van wij jij voor ook maar naar nog wordt zijn heeft hebben dat deze kun kunt geen omdat vandaag morgen moet bij aan ons onze jullie gisteren op om nu te er uit met alle",
    letters: "ë",
    fillers: "eh uh uhm ehm euh hm hmm",
    glue: "de het een en dat is zijn ben bent was waren heb hebt heeft hebben had hadden er in op aan bij te om van als die dit deze daar dan dus maar uur ze zich",
    drops: "nou eigenlijk gewoon even best echt heel erg zo ja hè hoor toch eens oké ok wel tja",
    tics: "zeg maar|weet je|weet je wel|ik bedoel|of zo|en zo|laten we zeggen|hoe heet het",
    asides: "ja goed precies juist kijk",
    kinds: &[
        ("not", "niet geen niets niks niemand nergens noch"),
        ("never", "nooit"),
        ("without", "zonder"),
        ("unless", "tenzij"),
        ("except", "behalve uitgezonderd"),
        ("only", "alleen enkel slechts"),
        ("until", "tot totdat"),
        ("before", "voordat"),
        ("after", "nadat"),
        ("if", "of indien mits"),
        ("must", "moet moeten moest moesten"),
        ("need", "hoef hoeft hoeven"),
        ("can", "kan kun kunt kunnen kon konden mag mogen"),
        ("should", "zou zouden"),
        ("will", "zal zullen"),
        ("want", "wil wilt willen wilde wilden"),
        ("maybe", "misschien mogelijk wellicht"),
        ("probably", "waarschijnlijk vermoedelijk"),
        ("think", "denk vermoed geloof"),
    ],
    persons: "ik me mij mijn|je jij jou jouw|u uw|hij hem|zij haar|wij we ons onze|jullie",
    groups: &["is zijn ben bent|was waren", "heb hebt heeft hebben|had hadden"],
    preps: "van|naar|voor|tegen|met|uit|boven|onder|achter|naast|tussen|over|door",
    alias: "t=het|'t=het|m'n=mijn|z'n=zijn|d'r=haar|da's=dat is|'n=een|'k=ik|effe=even|nie=niet|per cent=%",
    strong: "nee wacht|wacht nee|nee sorry|of beter|beter gezegd|ik bedoelde|nee toch|nee pardon",
    weak: "nee|sorry|ik bedoel|pardon|wacht|correctie|excuus",
    scratch: "vergeet dat|schrap dat",
    adding: "ook eveneens daarnaast beide nog extra",
    hollow: "reden probleem ding vraag punt hele elke iedere enkele alle",
    endings: "e en n s",
    numbers: "nul=0 één=1 twee=2 drie=3 vier=4 vijf=5 zes=6 zeven=7 acht=8 negen=9 tien=10 elf=11 twaalf=12 dertien=13 veertien=14 achttien=18 twintig=20 dertig=30 veertig=40 vijftig=50 zestig=60 zeventig=70 tachtig=80 negentig=90 honderd=*100 duizend=*1000 miljoen=*1000000 miljard=*1000000000",
    ones: "een",
    parts: "een=1",
    compounds: true,
    joiners: "en ën",
    ordinals: "eerst=1 derd=3 achtst=8",
    ordinal_endings: "de ste e",
    clock_before: "half=-30|kwart over=15|kwart voor=-15",
    clock_after: "",
    points: "punt komma",
    group: '.',
    spaced: false,
    elides: false,
    bare_verbs: false,
};

/// Swedish, with the words of Danish and Norwegian beside it.
const NORDIC: Tongue = Tongue {
    code: "sv",
    marks: "jag och inte är för att på det som av vi ett kan ska när från eller efter jeg ikke og hvis fordi skal må være blir går också nu här där dig mig vad till före men alla ut upp mycket med vid",
    letters: "åäöøæ",
    fillers: "öh öhm äh eh hm hmm øh",
    glue: "en ett den det de dem som att och är var vara varit har hade i på av så men då där här sig et er at der da os klockan klokka",
    drops: "alltså liksom typ ju väl egentligen faktiskt verkligen väldigt ganska ja jo okej ok asså",
    tics: "vet du|jag menar|så att säga|eller så|eller nåt|eller något",
    asides: "ja precis bra jo okej",
    kinds: &[
        ("not", "inte ej ingen inget inga ingenting icke ikke ingen intet ikkje"),
        ("never", "aldrig aldri"),
        ("without", "utan uden uten"),
        ("unless", "såvida medmindre"),
        ("except", "utom förutom undtagen unntatt"),
        ("only", "bara endast kun"),
        ("until", "tills förrän indtil"),
        ("before", "före innan før"),
        ("after", "efter etter efteråt"),
        ("if", "om ifall hvis"),
        ("must", "måste"),
        ("have to", "må"),
        ("can", "kan kunde kunne får"),
        ("should", "bör borde bør"),
        ("will", "ska skall skulle skal"),
        ("want", "vill ville vil"),
        ("maybe", "kanske kanskje måske möjligen"),
        ("probably", "nog troligen troligtvis antagligen sannolikt nok sandsynligvis"),
        ("think", "tror tycker"),
    ],
    persons: "jag mig min mitt mina jeg meg mit|du dig din ditt dina deg dit|han honom hans ham|hon henne hennes hun hende|vi oss vår vårt våra vores|ni era ert",
    groups: &["är er|var", "har|hade havde hadde"],
    preps: "från fra|till til|med|mot|över|under|bakom|mellan|för|hos|ur",
    alias: "dom=de|nån=någon|nåt=något|nåra=några|sen=sedan|sån=sådan|sånt=sådant|mej=mig|dej=dig|sej=sig|va=var|ba=bara|idag=i dag|imorgon=i morgon|igår=i går|ikväll=i kväll",
    strong: "nej vänta|vänta nej|nej förlåt|rättare sagt|eller rättare sagt|jag menade|eller snarare|nej vent|vent nej|nei vent",
    weak: "nej|förlåt|ursäkta|sorry|jag menar|vänta|nei|unnskyld|undskyld|jeg mener",
    scratch: "stryk det|glöm det|glem det",
    adding: "också även dessutom både också",
    hollow: "anledningen orsaken problemet grejen saken frågan hela varje enda alla",
    endings: "en et n t ar er or a na s e",
    numbers: "noll=0 två=2 tre=3 fyra=4 fem=5 sex=6 sju=7 åtta=8 nio=9 tio=10 elva=11 tolv=12 tretton=13 fjorton=14 femton=15 sexton=16 sjutton=17 arton=18 nitton=19 tjugo=20 trettio=30 fyrtio=40 femtio=50 sextio=60 sjuttio=70 åttio=80 nittio=90 hundra=*100 tusen=*1000 miljon=*1000000 miljoner=*1000000 miljard=*1000000000 to=2 fire=4 seks=6 syv=7 sju=7 otte=8 åtte=8 ti=10 elleve=11 tretten=13 fjorten=14 femten=15 seksten=16 sytten=17 atten=18 nitten=19 tyve=20 tjue=20 tredive=30 tretti=30 fyrre=40 førti=40 halvtreds=50 femti=50 tres=60 seksti=60 halvfjerds=70 sytti=70 firs=80 åtti=80 halvfems=90 nitti=90 hundrede=*100 hundre=*100 tusind=*1000",
    ones: "en ett et",
    parts: "en=1 ett=1",
    compounds: true,
    joiners: "og",
    ordinals: "första=1 förste=1 andra=2 tredje=3 fjärde=4 femte=5 sjätte=6 sjunde=7 åttonde=8 nionde=9 tionde=10 elfte=11 tolfte=12 trettonde=13 fjortonde=14 femtonde=15 sextonde=16 sjuttonde=17 artonde=18 nittonde=19 tjugonde=20 trettionde=30",
    ordinal_endings: "",
    clock_before: "halv=-30|kvart över=15|kvart i=-15",
    clock_after: "",
    points: "punkt komma",
    group: '.',
    spaced: true,
    elides: false,
    bare_verbs: false,
};

const SPANISH: Tongue = Tongue {
    code: "es",
    marks: "el los las una con del está pero muy cuando más y porque al hay ayer mañana tengo puedes es qué cómo también aquí hoy tienes hace",
    letters: "ñ¿¡",
    fillers: "eh em ehm mmm mm ah",
    glue: "el la los las un una unos unas y e que es son era eran ser está están estaba estaban fue de del a al en se lo le les ha han este esta esto ese esa eso estos estas",
    drops: "pues entonces realmente básicamente literalmente simplemente okay ok muy bueno",
    tics: "o sea|es decir|por así decirlo|a ver|qué sé yo|y tal|como que|o algo así|mejor dicho",
    asides: "este sabes digamos vale claro mira oye sí bien así bueno",
    kinds: &[
        ("not", "no nada nadie ningún ninguna ninguno ni tampoco"),
        ("never", "nunca jamás"),
        ("without", "sin"),
        ("except", "excepto salvo"),
        ("only", "solo sólo solamente únicamente"),
        ("until", "hasta"),
        ("before", "antes"),
        ("after", "después"),
        ("if", "si"),
        ("must", "debo debes debe debemos debéis deben"),
        ("should", "debería deberías deberíamos deberían"),
        ("can", "puedo puedes puede podemos podéis pueden podría podrías podríamos podrían"),
        ("maybe", "quizás quizá acaso posiblemente"),
        ("probably", "probablemente seguramente"),
        ("think", "creo supongo pienso"),
    ],
    persons: "yo me mi mis mí conmigo|tú tu tus te ti contigo|su sus usted ustedes suyo suya|nosotros nosotras nos nuestro nuestra nuestros nuestras|vosotros os vuestro vuestra|él|ella",
    groups: &["es son está están|era eran estaba estaban fue", "ha han|había habían"],
    preps: "de|a|para|por|con|sin|contra|sobre|bajo|entre|desde",
    alias: "del=de el|al=a el|pa=para|por ciento=%|cien=ciento",
    strong: "no espera|espera no|no perdón|perdón no|mejor dicho|quise decir|quiero decir|más bien|no no",
    weak: "no|perdón|perdona|disculpa|digo|espera|corrección|miento|o sea",
    scratch: "olvida eso|borra eso|tacha eso|olvídalo",
    adding: "también además ambos otro otra más",
    hollow: "razón problema cosa pregunta tema todo todos toda todas cada",
    endings: "s es",
    numbers: "cero=0 uno=1 dos=2 tres=3 cuatro=4 cinco=5 seis=6 siete=7 ocho=8 nueve=9 diez=10 once=11 doce=12 trece=13 catorce=14 quince=15 dieciséis=16 dieciseis=16 diecisiete=17 dieciocho=18 diecinueve=19 veinte=20 veintiuno=21 veintiún=21 veintiuna=21 veintidós=22 veintidos=22 veintitrés=23 veintitres=23 veinticuatro=24 veinticinco=25 veintiséis=26 veintiseis=26 veintisiete=27 veintiocho=28 veintinueve=29 treinta=30 cuarenta=40 cincuenta=50 sesenta=60 setenta=70 ochenta=80 noventa=90 ciento=100 doscientos=200 doscientas=200 trescientos=300 trescientas=300 cuatrocientos=400 cuatrocientas=400 quinientos=500 quinientas=500 seiscientos=600 seiscientas=600 setecientos=700 setecientas=700 ochocientos=800 ochocientas=800 novecientos=900 novecientas=900 mil=*1000 millón=*1000000 millones=*1000000",
    ones: "un una uno",
    parts: "",
    compounds: false,
    joiners: "y",
    ordinals: "primero=1 primer=1 primera=1 segundo=2 tercero=3 tercer=3 tercera=3 cuarto=4 quinto=5 sexto=6 séptimo=7 octavo=8 noveno=9 décimo=10",
    ordinal_endings: "",
    clock_before: "",
    clock_after: "y media=30|y cuarto=15|menos cuarto=-15",
    points: "punto coma",
    group: '.',
    spaced: false,
    elides: false,
    bare_verbs: true,
};

const FRENCH: Tongue = Tongue {
    code: "fr",
    marks: "le les des est une dans pour sur avec pas je ne qui nous vous cette du et il elle c'est j'ai qu'il mais aussi très parce être où au aux on ce n'est d'un d'une l'on s'il",
    letters: "œèêîûç",
    fillers: "euh heu hum hein",
    glue: "le la les l un une des du de d à au aux et que qu qui est sont être été était étaient a ont ai as avez avons avait avaient c ce cet cette ces ça il ils elle elles en y se s ne n dans sur h alors donc lui",
    drops: "ben bah bref voilà genre vraiment très assez simplement franchement enfin ouais ok okay",
    tics: "en fait|du coup|tu vois|tu sais|vous savez|vous voyez|je veux dire|on va dire|c est à dire|comment dire|ou quelque chose|bon ben",
    asides: "bon oui quoi bien voilà tiens",
    kinds: &[
        ("not", "pas rien personne aucun aucune ni"),
        ("never", "jamais"),
        ("no more", "plus"),
        ("without", "sans"),
        ("except", "sauf excepté hormis"),
        ("only", "seulement uniquement juste"),
        ("until", "jusque"),
        ("before", "avant"),
        ("after", "après"),
        ("if", "si"),
        ("must", "dois doit devons devez doivent"),
        ("should", "devrais devrait devrions devriez devraient"),
        ("can", "peux peut pouvons pouvez peuvent pourrais pourrait pourrions pourriez pourraient"),
        ("maybe", "peutêtre"),
        ("probably", "probablement sûrement"),
        ("think", "crois pense suppose"),
    ],
    persons: "je j me m moi mon ma mes|tu te t toi ton ta tes|nous notre nos|vous votre vos|on",
    groups: &[
        "il|elle",
        "ils|elles",
        "est sont|était étaient",
        "a ont|avait avaient",
        "son sa ses|mon ma mes|ton ta tes|votre vos|notre nos|leur leurs",
    ],
    preps: "de d du des|à au aux|pour|par|avec|sans|contre|sous|chez|entre|vers",
    alias: "s'il=si il|s'ils=si ils|t'as=tu as|t'es=tu es|chuis=je suis|pour cent=%|y a=il y a|peut être=peutêtre|heure=h|heures=h|jusqu=jusque|cents=cent|vingts=vingt",
    strong: "non attends|attends non|non pardon|pardon non|ou plutôt|plutôt|je voulais dire|non en fait",
    weak: "non|pardon|excuse moi|excusez moi|désolé|désolée|enfin|je veux dire|attends|correction",
    scratch: "oublie ça|efface ça|raye ça",
    adding: "aussi également encore autre",
    hollow: "raison problème chose question truc fait tout tous toute toutes chaque",
    endings: "s x e es",
    numbers: "zéro=0 deux=2 trois=3 quatre=4 cinq=5 six=6 sept=7 huit=8 neuf=9 dix=10 onze=11 douze=12 treize=13 quatorze=14 quinze=15 seize=16 vingt=20 trente=30 quarante=40 cinquante=50 soixante=60 septante=70 huitante=80 octante=80 nonante=90 cent=*100 mille=*1000 million=*1000000 millions=*1000000 milliard=*1000000000",
    ones: "un une",
    parts: "",
    compounds: false,
    joiners: "et",
    ordinals: "premier=1 première=1 deuxième=2 second=2 seconde=2 troisième=3 quatrième=4 cinquième=5 sixième=6 septième=7 huitième=8 neuvième=9 dixième=10",
    ordinal_endings: "",
    clock_before: "",
    clock_after: "h et demie=30|h et demi=30|h et quart=15|h moins le quart=-15",
    points: "point virgule",
    group: '.',
    spaced: true,
    elides: true,
    bare_verbs: false,
};

const ITALIAN: Tongue = Tongue {
    code: "it",
    marks: "il gli che non è per della sono di questo più anche se perché alla ho nel dal ci della degli delle sul c'è l'ho dell'anno questa puoi oggi domani ieri quando ha",
    letters: "ìòù",
    fillers: "ehm eh mm uhm ah",
    glue: "il lo la i gli le l un uno una di d e ed che è sono era erano a ad in su da si ci c ne ha hanno aveva questo questa quello quella s lì",
    drops: "allora dunque cioè insomma praticamente davvero proprio quindi beh boh ok okay vabbè ecco diciamo",
    tics: "per così dire|voglio dire|come dire|in pratica|diciamo così|cioè voglio dire",
    asides: "sì sai bene tipo certo senti guarda",
    kinds: &[
        ("not", "non niente nulla nessuno nessuna nessun né nemmeno neanche neppure"),
        ("never", "mai"),
        ("without", "senza"),
        ("except", "tranne eccetto salvo"),
        ("only", "solo soltanto solamente unicamente"),
        ("until", "fino finché"),
        ("before", "prima"),
        ("after", "dopo"),
        ("if", "se"),
        ("must", "devo devi deve dobbiamo dovete devono"),
        ("should", "dovrei dovresti dovrebbe dovremmo dovreste dovrebbero"),
        ("can", "posso puoi può possiamo potete possono potrei potresti potrebbe potremmo potreste potrebbero"),
        ("maybe", "forse magari"),
        ("probably", "probabilmente"),
        ("think", "credo penso suppongo"),
    ],
    persons: "io mi mio mia miei mie me|tu ti tuo tua tuoi tue te|suo sua suoi sue|noi nostro nostra nostri nostre|voi vostro vostra vi|lui|lei",
    groups: &["è sono|era erano", "ha hanno|aveva avevano", "da|a ad|in"],
    preps: "di d|a ad|da|per|con|senza|contro|sotto|tra|fra",
    alias: "del=di il|dello=di lo|della=di la|dei=di i|degli=di gli|delle=di le|dell=di l|al=a il|allo=a lo|alla=a la|ai=a i|agli=a gli|alle=a le|all=a l|dal=da il|dallo=da lo|dalla=da la|dai=da i|dagli=da gli|dalle=da le|dall=da l|nel=in il|nello=in lo|nella=in la|nei=in i|negli=in gli|nelle=in le|nell=in l|sul=su il|sullo=su lo|sulla=su la|sui=su i|sulle=su le|sull=su l|per cento=%",
    strong: "no aspetta|aspetta no|no scusa|scusa no|o meglio|volevo dire|anzi no|no anzi|o piuttosto",
    weak: "no|scusa|scusate|scusami|anzi|voglio dire|aspetta|correzione|pardon|cioè",
    scratch: "lascia stare|cancella questo",
    adding: "anche inoltre pure entrambi altro altra altri",
    hollow: "motivo problema cosa domanda punto fatto tutto tutti tutta tutte ogni",
    endings: "",
    numbers: "zero=0 due=2 tre=3 quattro=4 cinque=5 sei=6 sette=7 otto=8 nove=9 dieci=10 undici=11 dodici=12 tredici=13 quattordici=14 quindici=15 sedici=16 diciassette=17 diciotto=18 diciannove=19 venti=20 trenta=30 quaranta=40 cinquanta=50 sessanta=60 settanta=70 ottanta=80 novanta=90 cento=*100 mille=*1000 mila=*1000 milione=*1000000 milioni=*1000000",
    ones: "un uno una",
    parts: "un=1 uno=1 tré=3 vent=20 trent=30 quarant=40 cinquant=50 sessant=60 settant=70 ottant=80 novant=90 cent=*100",
    compounds: true,
    joiners: "e",
    ordinals: "primo=1 secondo=2 terzo=3 terza=3 quarto=4 quinto=5 sesto=6 settimo=7 ottavo=8 nono=9 decimo=10",
    ordinal_endings: "",
    clock_before: "",
    clock_after: "e mezza=30|e mezzo=30|e un quarto=15|meno un quarto=-15",
    points: "punto virgola",
    group: '.',
    spaced: false,
    elides: true,
    bare_verbs: true,
};

const PORTUGUESE: Tongue = Tongue {
    code: "pt",
    marks: "não os uma com você está isso muito também em do da no na ao quando eu ele ela tem hoje porque às são já meu minha amanhã depois ontem até vai",
    letters: "ãõçê",
    fillers: "hum ahn ah eh hã hm",
    glue: "o a os as um uma uns umas de e é em que está estão estava são ser foi era à às por isto isso esta este essa esse ele",
    drops: "então assim sabe realmente basicamente simplesmente daí ok okay aí",
    tics: "tipo assim|quer dizer|sei lá|digamos assim|por assim dizer|vamos dizer|e tal|ou algo assim",
    asides: "bom olha certo claro tipo sim beleza bem né sabe",
    kinds: &[
        ("not", "não nada ninguém nenhum nenhuma nem tampouco"),
        ("never", "nunca jamais"),
        ("without", "sem"),
        ("except", "exceto salvo"),
        ("only", "só somente apenas unicamente"),
        ("until", "até"),
        ("before", "antes"),
        ("after", "depois após"),
        ("if", "se caso"),
        ("must", "devo deve devemos devem"),
        ("should", "deveria deveríamos deveriam"),
        ("can", "posso pode podes podemos podem podia poderia poderíamos poderiam"),
        ("maybe", "talvez"),
        ("probably", "provavelmente"),
        ("think", "acho creio suponho penso"),
    ],
    persons: "eu me mim meu minha meus minhas comigo|tu te ti teu tua contigo|você vocês|seu sua seus suas|nós nosso nossa nossos nossas",
    groups: &["é são está estão|era foi estava", "ele|ela"],
    preps: "de|a|para|por|com|sem|contra|sobre|sob|entre",
    alias: "do=de o|da=de a|dos=de os|das=de as|no=em o|na=em a|nos=em os|nas=em as|ao=a o|aos=a os|à=a a|às=a as|pelo=por o|pela=por a|num=em um|numa=em uma|tô=estou|tá=está|tava=estava|pra=para|pro=para o|pras=para as|cê=você|vc=você|por cento=%|reais=r$|real=r$",
    strong: "não espera|espera não|não desculpa|ou melhor|quis dizer|aliás não",
    weak: "não|desculpa|desculpe|perdão|aliás|quer dizer|espera|correção|digo|minto",
    scratch: "esquece isso|apaga isso|risca isso",
    adding: "também além ambos outro outra mais",
    hollow: "razão motivo problema coisa questão pergunta todo todos toda todas cada",
    endings: "s es",
    numbers: "zero=0 dois=2 duas=2 três=3 quatro=4 cinco=5 seis=6 sete=7 oito=8 nove=9 dez=10 onze=11 doze=12 treze=13 catorze=14 quatorze=14 quinze=15 dezesseis=16 dezasseis=16 dezessete=17 dezassete=17 dezoito=18 dezenove=19 dezanove=19 vinte=20 trinta=30 quarenta=40 cinquenta=50 sessenta=60 setenta=70 oitenta=80 noventa=90 cem=100 cento=100 duzentos=200 duzentas=200 trezentos=300 trezentas=300 quatrocentos=400 quatrocentas=400 quinhentos=500 quinhentas=500 seiscentos=600 seiscentas=600 setecentos=700 setecentas=700 oitocentos=800 oitocentas=800 novecentos=900 novecentas=900 mil=*1000 milhão=*1000000 milhões=*1000000",
    ones: "um uma",
    parts: "",
    compounds: false,
    joiners: "e",
    ordinals: "primeiro=1 primeira=1 segundo=2 terceiro=3 quarto=4 quinto=5 sexto=6 sétimo=7 oitavo=8 nono=9 décimo=10",
    ordinal_endings: "",
    clock_before: "",
    clock_after: "e meia=30",
    points: "ponto vírgula",
    group: '.',
    spaced: false,
    elides: false,
    bare_verbs: true,
};

const POLISH: Tongue = Tongue {
    code: "pl",
    marks: "się nie jest na że czy ale jak już jestem są od przez dla może tylko bo więc mi jutro dziś wczoraj jeśli gdy proszę będzie po pod przed do",
    letters: "ąćęłńśźż",
    fillers: "yyy yy eee eeee ee hm hmm mmm",
    glue: "i w we na że jest są był była było to ten ta te tego tej a ale z ze o się by",
    drops: "no jakby właściwie dosłownie naprawdę bardzo znaczy ok okej więc",
    tics: "w sumie|po prostu|to znaczy|że tak powiem|w sensie|no wiesz|czy coś|jakby to powiedzieć",
    asides: "wiesz wiecie tak dobra dobrze słuchaj jasne no",
    kinds: &[
        ("not", "nie nic nikt nikogo żaden żadna żadnego żadnej ani nigdzie"),
        ("never", "nigdy"),
        ("without", "bez beze"),
        ("except", "oprócz poza"),
        ("only", "tylko jedynie wyłącznie"),
        ("until", "dopóki dopóty aż"),
        ("before", "zanim przed"),
        ("after", "po"),
        ("if", "jeśli jeżeli czy gdyby"),
        ("must", "muszę musisz musi musimy musicie muszą"),
        ("should", "powinienem powinnam powinieneś powinnaś powinien powinna powinniśmy powinni"),
        ("can", "mogę możesz może możemy możecie mogą można mógłby mógłbym mogłabym"),
        ("will", "będę będziesz będzie będziemy będą"),
        ("probably", "prawdopodobnie pewnie chyba"),
        ("think", "myślę sądzę uważam"),
    ],
    persons: "ja mnie mi mój moja moje mojego mojej|ty cię ci ciebie twój twoja twoje twojego|on jego jemu mu|ona jej ją|my nas nam nasz nasza nasze|wy was wam wasz|pan pana panu|pani panią",
    groups: &["jest są|był była było"],
    preps: "do|od|z ze|dla|bez|na|pod|nad|przy|między",
    alias: "procent=%|złoty=zł|złote=zł|złotych=zł|złotego=zł",
    strong: "nie czekaj|czekaj nie|nie przepraszam|przepraszam nie|albo raczej|a raczej|chciałem powiedzieć|miałem na myśli",
    weak: "nie|przepraszam|sorry|to znaczy|czekaj|znaczy|poprawka|wróć",
    scratch: "zapomnij o tym|skreśl to|wykreśl to",
    adding: "też także również oba jeszcze",
    hollow: "powód problem rzecz sprawa pytanie cały wszystko wszystkie każdy",
    endings: "",
    numbers: "zero=0 dwa=2 dwie=2 dwóch=2 dwu=2 trzy=3 trzech=3 cztery=4 czterech=4 pięć=5 pięciu=5 sześć=6 sześciu=6 siedem=7 siedmiu=7 osiem=8 ośmiu=8 dziewięć=9 dziewięciu=9 dziesięć=10 dziesięciu=10 jedenaście=11 dwanaście=12 trzynaście=13 czternaście=14 piętnaście=15 szesnaście=16 siedemnaście=17 osiemnaście=18 dziewiętnaście=19 dwadzieścia=20 trzydzieści=30 czterdzieści=40 pięćdziesiąt=50 sześćdziesiąt=60 siedemdziesiąt=70 osiemdziesiąt=80 dziewięćdziesiąt=90 sto=100 dwieście=200 trzysta=300 czterysta=400 pięćset=500 sześćset=600 siedemset=700 osiemset=800 dziewięćset=900 tysiąc=*1000 tysiące=*1000 tysięcy=*1000 milion=*1000000 miliony=*1000000 milionów=*1000000",
    ones: "jeden jedna jedno",
    parts: "",
    compounds: false,
    joiners: "",
    ordinals: "pierwsz=1 drug=2 trzec=3 czwart=4 piąt=5 szóst=6 siódm=7 ósm=8 dziewiąt=9 dziesiąt=10 jedenast=11 dwunast=12 trzynast=13 czternast=14 piętnast=15 szesnast=16 siedemnast=17 osiemnast=18 dziewiętnast=19 dwudziest=20 trzydziest=30",
    ordinal_endings: "y a e ego ej emu ym ą i iego iej iemu im ia ie",
    clock_before: "wpół do=-30|kwadrans po=15|za kwadrans=-15",
    clock_after: "",
    points: "przecinek kropka",
    group: '.',
    spaced: true,
    elides: false,
    bare_verbs: true,
};

const ALL: [&Tongue; 9] = [
    &ENGLISH,
    &GERMAN,
    &SPANISH,
    &FRENCH,
    &ITALIAN,
    &PORTUGUESE,
    &DUTCH,
    &POLISH,
    &NORDIC,
];

/// Units as they are said and as they are written, in every language.
const UNITS: &str = "euro=€ euros=€ eur=€ dollar=$ dollars=$ usd=$ dólar=$ dólares=$ dolar=$ dolary=$ dolarów=$ pound=£ pounds=£ gbp=£ percent=% prozent=% procent=% procenten=% krona=kr kronor=kr kroner=kr sek=kr kilometer=km kilometers=km kilometre=km kilometres=km kilometern=km kilómetro=km kilómetros=km kilomètre=km kilomètres=km kilometro=km chilometro=km chilometri=km quilómetro=km quilómetros=km quilômetro=km quilômetros=km kilometr=km kilometry=km kilometrów=km kilo=kg kilos=kg kilogram=kg kilograms=kg kilogramm=kg quilo=kg quilos=kg chilo=kg chili=kg centimeter=cm centimeters=cm zentimeter=cm centímetros=cm centimètres=cm centimetri=cm centimetrów=cm";

/// What a word is to the check. Several can hold at once: "so" builds a
/// sentence and is said for its sound.
#[derive(Clone, Copy, Default)]
pub(super) struct Word {
    pub kind: Option<&'static str>,
    pub person: Option<u8>,
    pub glue: bool,
    pub drop: bool,
    pub aside: bool,
    pub adding: bool,
    pub hollow: bool,
    pub unit: bool,
}

impl Word {
    /// Whether the word carries a point of its own.
    pub fn content(self) -> bool {
        self.kind.is_none() && self.person.is_none() && !self.glue && !self.drop
    }
}

/// How sure a correction is, and how far back it can reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cue {
    Weak,
    Strong,
    Scratch,
}

type Phrase = (Vec<&'static str>, Cue);

/// The lists of one language as maps, made for one check and dropped after.
pub(super) struct Lexicon {
    pub tongue: &'static Tongue,
    words: HashMap<&'static str, Word>,
    fillers: &'static str,
    alias: HashMap<&'static str, &'static str>,
    pub phrases: Vec<(Vec<&'static str>, Vec<&'static str>)>,
    pub tics: Vec<Vec<&'static str>>,
    pub cues: Vec<Phrase>,
    pub groups: Vec<Vec<Vec<&'static str>>>,
    preps: HashMap<&'static str, u8>,
    numbers: HashMap<&'static str, (u64, bool)>,
    ordinals: HashMap<&'static str, u64>,
    parts: Vec<(&'static str, u64, bool)>,
    pub before: Vec<(Vec<&'static str>, i64)>,
    pub after: Vec<(Vec<&'static str>, i64)>,
}

fn split(list: &'static str) -> impl Iterator<Item = &'static str> {
    list.split(' ').filter(|w| !w.is_empty())
}

fn phrases(list: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    list.split('|')
        .filter(|p| !p.is_empty())
        .map(|p| split(p).collect())
}

fn pairs(list: &'static str) -> impl Iterator<Item = (&'static str, u64, bool)> {
    split(list).filter_map(|p| {
        let (word, value) = p.split_once('=')?;
        let scale = value.starts_with('*');
        Some((word, value.trim_start_matches('*').parse().ok()?, scale))
    })
}

fn minutes(list: &'static str) -> Vec<(Vec<&'static str>, i64)> {
    list.split('|')
        .filter_map(|p| {
            let (words, value) = p.split_once('=')?;
            Some((split(words).collect(), value.parse().ok()?))
        })
        .collect()
}

/// The language of a text, or none where no list fits it well.
fn of(text: &str) -> &'static Tongue {
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut all = 0;
    for w in text.split_whitespace().take(400) {
        let w = w
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
            .replace('’', "'");
        if !w.is_empty() && !w.contains(|c: char| c.is_ascii_digit()) {
            all += 1;
            *seen.entry(w).or_default() += 1;
        }
    }
    let mut best = (0, 0, &NONE);
    for tongue in ALL {
        let count = |list: &'static str| -> u32 {
            list.split([' ', '|'])
                .filter_map(|w| seen.get(w))
                .copied()
                .sum()
        };
        // Words with a letter only a few of the languages have.
        let spelled: u32 = seen
            .iter()
            .filter(|(w, _)| w.contains(|c| tongue.letters.contains(c)))
            .map(|(_, n)| n)
            .sum();
        let sure = count(tongue.marks);
        let mut score = sure * 3 + count(tongue.glue) + count(tongue.persons) + spelled;
        score += count(tongue.drops) + count(tongue.fillers) * 2;
        for (_, list) in tongue.kinds {
            score += count(list) * 2;
        }
        for (word, ..) in pairs(tongue.numbers) {
            score += seen.get(word).map_or(0, |n| n * 2);
        }
        if score > best.0 {
            best = (score, sure, tongue);
        }
    }
    let (score, sure, tongue) = best;
    // One shared word is no language: "de" is a word in five of them. A few
    // words with no sure sign are read as English, where most of them come
    // from: "Meet at 3, no, 4."
    if sure > 1 && score * 5 >= all || score * 2 >= all {
        tongue
    } else if all < 6 && text.is_ascii() {
        &ENGLISH
    } else {
        &NONE
    }
}

/// Whether a text is in another language than English, where a lone "i" is
/// no "I": it is "and" in Polish and "in" in Swedish.
pub(super) fn foreign(text: &str) -> bool {
    !matches!(of(text).code, "" | "en")
}

/// Whether "um" and "er" are words here: "um ponto oito", "toget er aflyst".
pub(super) fn has_um(text: &str) -> bool {
    matches!(of(text).code, "de" | "nl" | "pt" | "sv")
}

impl Lexicon {
    pub fn of(text: &str) -> Self {
        Self::new(of(text))
    }

    fn new(tongue: &'static Tongue) -> Self {
        let mut words: HashMap<&'static str, Word> = HashMap::with_capacity(320);
        let mut mark = |list: &'static str, set: &dyn Fn(&mut Word)| {
            for w in split(list) {
                set(words.entry(w).or_default());
            }
        };
        mark(tongue.glue, &|w| w.glue = true);
        mark(tongue.ones, &|w| w.glue = true);
        mark(tongue.drops, &|w| w.drop = true);
        mark(tongue.asides, &|w| w.aside = true);
        mark(tongue.adding, &|w| w.adding = true);
        mark(tongue.hollow, &|w| w.hollow = true);
        for (kind, list) in tongue.kinds {
            mark(list, &|w| w.kind = Some(kind));
        }
        for (i, list) in tongue.persons.split('|').enumerate() {
            mark(list, &|w| w.person = Some(i as u8));
        }
        let mut alias = HashMap::new();
        let mut long = Vec::new();
        for (from, to) in tongue.alias.split('|').filter_map(|p| p.split_once('=')) {
            if from.contains(' ') {
                long.push((split(from).collect(), split(to).collect()));
            } else {
                alias.insert(from, to);
            }
        }
        for (from, to) in UNITS.split(' ').filter_map(|p| p.split_once('=')) {
            alias.entry(from).or_insert(to);
        }
        let mut cues: Vec<Phrase> = Vec::new();
        for (list, cue) in [
            (tongue.strong, Cue::Strong),
            (tongue.weak, Cue::Weak),
            (tongue.scratch, Cue::Scratch),
        ] {
            cues.extend(phrases(list).map(|p| (p, cue)));
        }
        // The longest one that fits is the one that was said.
        cues.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        Self {
            tongue,
            words,
            fillers: tongue.fillers,
            alias,
            phrases: long,
            tics: phrases(tongue.tics).collect(),
            cues,
            groups: tongue
                .groups
                .iter()
                .map(|g| g.split('|').map(|a| split(a).collect()).collect())
                .collect(),
            preps: tongue
                .preps
                .split('|')
                .enumerate()
                .flat_map(|(i, list)| split(list).map(move |w| (w, i as u8)))
                .collect(),
            numbers: pairs(tongue.numbers).map(|(w, v, s)| (w, (v, s))).collect(),
            ordinals: pairs(tongue.ordinals).map(|(w, v, _)| (w, v)).collect(),
            parts: {
                let mut parts: Vec<_> = pairs(tongue.numbers)
                    .chain(pairs(tongue.parts))
                    .filter(|_| tongue.compounds)
                    .collect();
                // "Femtio" before "fem", or fifty is five and ten.
                parts.sort_by_key(|p| std::cmp::Reverse(p.0.len()));
                parts
            },
            before: minutes(tongue.clock_before),
            after: minutes(tongue.clock_after),
        }
    }

    pub fn word(&self, key: &str) -> Word {
        let unit = matches!(key, "€" | "$" | "£" | "%" | "r$" | "zł" | "kr");
        let mut word = self.words.get(key).copied().unwrap_or_default();
        word.unit = unit || matches!(key, "km" | "kg" | "cm");
        word
    }

    pub fn filler(&self, key: &str) -> bool {
        self.fillers.split(' ').any(|f| f == key) && !key.is_empty()
    }

    pub fn alias(&self, key: &str) -> Option<&'static str> {
        self.alias.get(key).copied()
    }

    pub fn one(&self, key: &str) -> bool {
        self.tongue.ones.split(' ').any(|w| w == key) && !key.is_empty()
    }

    pub fn prep(&self, key: &str) -> Option<u8> {
        self.preps.get(key).copied()
    }

    pub fn point(&self, key: &str) -> bool {
        self.tongue.points.split(' ').any(|w| w == key) && !key.is_empty()
    }

    pub fn joiner(&self, key: &str) -> bool {
        self.tongue.joiners.split(' ').any(|w| w == key) && !key.is_empty()
    }

    /// The value of a number word, and whether it multiplies.
    pub fn number(&self, key: &str) -> Option<(u64, bool)> {
        self.numbers
            .get(key)
            .copied()
            .or_else(|| Some((self.compound(key)?, false)))
    }

    /// "Vierhundertfünfzig", "achtentwintig" and "quattrocentocinquanta".
    fn compound(&self, key: &str) -> Option<u64> {
        if self.parts.is_empty() || key.len() < 6 {
            return None;
        }
        fn walk(lexicon: &Lexicon, rest: &str, total: u64, open: u64, count: usize) -> Option<u64> {
            if rest.is_empty() {
                return (count >= 2).then_some(total + open);
            }
            for &(part, value, scale) in &lexicon.parts {
                let Some(rest) = rest.strip_prefix(part) else {
                    continue;
                };
                let (total, open) = match (scale, value) {
                    (true, 100) => (total, open.max(1) * 100),
                    (true, _) => (total + open.max(1) * value, 0),
                    _ => (total, open + value),
                };
                if let Some(v) = walk(lexicon, rest, total, open, count + 1) {
                    return Some(v);
                }
                // The "und" of "fünfundzwanzig" stands after a single digit.
                if !scale && value < 10 {
                    for joiner in split(lexicon.tongue.joiners) {
                        if let Some(rest) = rest.strip_prefix(joiner).filter(|r| !r.is_empty()) {
                            if let Some(v) = walk(lexicon, rest, total, open, count + 1) {
                                return Some(v);
                            }
                        }
                    }
                }
            }
            None
        }
        walk(self, key, 0, 0, 0)
    }

    /// "Third", "dritten", "trzeciego" and "tjugoförsta".
    pub fn ordinal(&self, key: &str) -> Option<u64> {
        if self.tongue.ordinal_endings.is_empty() {
            return self.ordinals.get(key).copied().or_else(|| {
                self.parts.iter().find_map(|&(tens, value, _)| {
                    let rest = key.strip_prefix(tens)?;
                    let unit = self.ordinals.get(rest)?;
                    ((20..100).contains(&value) && *unit < 10).then_some(value + unit)
                })
            });
        }
        // Longest ending first, so "zwölften" loses "ten" and not "en".
        let mut endings: Vec<_> = split(self.tongue.ordinal_endings).collect();
        endings.sort_by_key(|e| std::cmp::Reverse(e.len()));
        endings.into_iter().find_map(|ending| {
            let root = key.strip_suffix(ending)?;
            if let Some(v) = self.ordinals.get(root) {
                return Some(*v);
            }
            // A number word with a short ending is no ordinal: "achten".
            let own = ending.starts_with(['t', 's', 'd']);
            self.numbers
                .get(root)
                .filter(|(_, scale)| !scale)
                .map(|(v, _)| *v)
                .or_else(|| self.compound(root))
                .filter(|_| own && !self.parts.is_empty())
        })
    }

    /// Whether two words differ in an accent alone: "autobus" and "autobús".
    /// On a last vowel the accent makes another word: "mando" and "mandó".
    pub fn same_letters(&self, a: &str, b: &str) -> bool {
        let plain = |w: &str| -> String {
            w.chars()
                .map(|c| match c {
                    'á' | 'à' | 'â' | 'ã' => 'a',
                    'é' | 'è' | 'ê' | 'ë' => 'e',
                    'í' | 'ì' | 'î' | 'ï' => 'i',
                    'ó' | 'ò' | 'ô' | 'õ' => 'o',
                    'ú' | 'ù' | 'û' => 'u',
                    'ç' => 'c',
                    'ñ' => 'n',
                    c => c,
                })
                .collect()
        };
        matches!(self.tongue.code, "es" | "fr" | "it" | "pt")
            && a.chars().next_back() == b.chars().next_back()
            && plain(a) == plain(b)
    }

    /// Whether two words are one word with another ending.
    pub fn same_stem(&self, a: &str, b: &str) -> bool {
        if self.tongue.code == "en" {
            // "Shipped" is not "ship": the time would be another.
            let past = |w: &str| w.ends_with("ed");
            return past(a) == past(b) && super::guard::stem(a) == super::guard::stem(b);
        }
        let shared = a
            .char_indices()
            .zip(b.chars())
            .take_while(|((_, x), y)| x == y)
            .map(|((i, x), _)| i + x.len_utf8())
            .last()
            .unwrap_or(0);
        let ending = |rest: &str| rest.is_empty() || split(self.tongue.endings).any(|e| e == rest);
        // One ending may be the start of the other's: "e" and "en".
        a[..shared].chars().count() >= 4 && ending(&a[shared..]) && ending(&b[shared..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_words_of_every_language_have_their_value() {
        for (tongue, word, value) in [
            (&GERMAN, "zweihundertfünfzig", 250),
            (&GERMAN, "neunundvierzig", 49),
            (&GERMAN, "zweitausenddreihundert", 2300),
            (&GERMAN, "neunzehnhundert", 1900),
            (&DUTCH, "vierhonderdvijftig", 450),
            (&DUTCH, "tweeëntwintig", 22),
            (&DUTCH, "zeventien", 17),
            (&ITALIAN, "quattrocentocinquanta", 450),
            (&ITALIAN, "ventuno", 21),
            (&ITALIAN, "centottanta", 180),
            (&ITALIAN, "duemila", 2000),
            (&NORDIC, "fyrahundrafemtio", 450),
            (&NORDIC, "tjugofem", 25),
        ] {
            let lexicon = Lexicon::new(tongue);
            assert_eq!(lexicon.number(word).map(|n| n.0), Some(value), "{word}");
        }
        for (tongue, word, value) in [
            (&GERMAN, "dritten", 3),
            (&GERMAN, "zwölften", 12),
            (&GERMAN, "einundzwanzigsten", 21),
            (&POLISH, "trzeciego", 3),
            (&POLISH, "dziesiątej", 10),
            (&NORDIC, "tjugoförsta", 21),
            (&DUTCH, "derde", 3),
        ] {
            assert_eq!(Lexicon::new(tongue).ordinal(word), Some(value), "{word}");
        }
        for (tongue, word) in [
            (&GERMAN, "achtung"),
            (&GERMAN, "leiten"),
            (&ITALIAN, "tende"),
        ] {
            let lexicon = Lexicon::new(tongue);
            assert!(
                lexicon.number(word).is_none() && lexicon.ordinal(word).is_none(),
                "{word}"
            );
        }
    }

    #[test]
    fn a_language_is_known_by_its_words() {
        for (text, code) in [
            ("we need twenty five chairs", "en"),
            ("Meet at 3, no, 4.", "en"),
            ("wir brauchen siebzehn Stühle für die Feier", "de"),
            ("no abras la puerta del horno", "es"),
            ("je sais pas encore si on part", "fr"),
            ("non spegnere il computer", "it"),
            ("não paga o boleto antes de sexta", "pt"),
            ("ik wilde vragen of de sleutel bij jou ligt", "nl"),
            ("nie wyłączaj pieca w piwnicy", "pl"),
            ("stäng inte av värmen i källaren", "sv"),
            ("du må ikke slukke for varmen", "sv"),
            (
                "yarın sabah toplantıya biraz geç geleceğim çünkü tren iptal edildi",
                "",
            ),
            (
                "tulen huomenna vähän myöhemmin koska juna on taas peruttu",
                "",
            ),
        ] {
            assert_eq!(of(text).code, code, "{text}");
        }
    }
}
