use super::{
    super::stage::{self, on_stage, Scratch},
    *,
};
use crate::files::guest::tests::{start_pictures, Odd, CRASHES_WHEN_ASKED, HANGS_WHEN_ASKED, TYPE};
use platform_win::{
    insides::pages,
    pictures::{sample, Form},
};
use std::sync::mpsc;

struct Asker {
    looks: Arc<Looks>,
    told: mpsc::Receiver<(u64, Told)>,
    dir: Scratch,
    ticket: u64,
}
impl Asker {
    fn new(name: &str) -> Self {
        let (send, told) = mpsc::channel();
        Self {
            looks: Looks::new(move |ticket, told| {
                let _ = send.send((ticket, told));
            }),
            told,
            dir: Scratch::new(name),
            ticket: 0,
        }
    }
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
    fn ask(&mut self, path: &Path, what: What) -> u64 {
        self.ticket += 1;
        self.looks.ask(Ask {
            ticket: self.ticket,
            path: path.into(),
            room: (400, 300),
            icon: 96,
            words: true,
            what,
        });
        self.ticket
    }
    fn hear(&self) -> Told {
        let (ticket, told) = self.told.recv_timeout(Duration::from_secs(15)).unwrap();
        assert_eq!(ticket, self.ticket);
        told
    }
    /// What Windows says of a file, and what is in it.
    fn look(&mut self, name: &str, bytes: &[u8]) -> (Facts, Body) {
        let path = self.file(name, bytes);
        self.ask(&path, What::All);
        let Told::Facts(facts) = self.hear() else {
            panic!("{name}")
        };
        let Told::Body(body) = self.hear() else {
            panic!("{name}")
        };
        (facts, body)
    }
}
type Size = (u32, u32);
/// How large a picture is, and how large its file says it is.
fn sizes(body: &Body) -> Option<(Size, Option<Size>)> {
    match body {
        Body::Picture { image, of, .. } => Some(((image.width, image.height), *of)),
        _ => None,
    }
}

#[test]
fn what_is_in_a_file_is_found_and_said() {
    on_stage(|| {
        let mut a = Asker::new("looks");
        let photo = sample::image(Form::Jpeg, (1200, 900), 3).unwrap();
        let (facts, body) = a.look("photo.JPG", &photo);
        assert_eq!(
            (&*facts.name, facts.is.unwrap().folder),
            ("photo.JPG", false)
        );
        assert!(!facts.kind.is_empty());
        assert_eq!(sizes(&body), Some(((400, 300), Some((1200, 900)))));
        let (_, body) = a.look("code.rs", b"fn main() {}\n");
        assert!(matches!(body, Body::Text(t) if t.code && t.lines == 1));
        // What says it is an image and is none, what has no ending, and what
        // holds nothing.
        let (_, body) = a.look("words.png", b"These are words.");
        assert!(matches!(body, Body::Icon(Some(_), None)));
        let (_, body) = a.look("LICENSE", b"You may.\n");
        assert!(matches!(body, Body::Text(t) if !t.code));
        let (_, body) = a.look("empty.txt", b"");
        assert!(matches!(body, Body::Icon(Some(_), None)));
        let (_, body) = a.look("some.bin", &[0, 1, 2, 3, 200, 0, 0]);
        assert!(matches!(body, Body::Icon(Some(_), None)));
        // Nobody of others is there to be asked, so these are what is left.
        let (_, body) = a.look("paper.pdf", &pages::sample(&[(300, 400)]));
        assert!(matches!(body, Body::Icon(..)));

        let dir = a.dir.0.clone();
        a.ask(&dir, What::All);
        let Told::Facts(facts) = a.hear() else {
            panic!()
        };
        assert_eq!(
            (&*facts.kind, facts.is.unwrap().folder),
            (&*kind(ANY_FOLDER, 16).words, true)
        );
        assert!(matches!(a.hear(), Told::Body(Body::Folder(s)) if s.files == 7));
        assert!(matches!(a.hear(), Told::Body(Body::Folder(s)) if s.whole));
        a.ask(&dir.join("gone.txt"), What::All);
        assert!(matches!(a.hear(), Told::Body(Body::Icon(None, None))))
    })
}

#[test]
fn a_zip_preview_reads_the_directory_and_rejects_bogus_content() {
    on_stage(|| {
        let mut a = Asker::new("zip-look");
        let mut empty = [0; 22];
        empty[..4].copy_from_slice(b"PK\x05\x06");
        let (_, body) = a.look("empty.ZIP", &empty);
        assert!(matches!(body, Body::Archive(dir) if dir.entries.is_empty() && dir.total == 0));
        let (_, body) = a.look("bad.zip", b"not a zip");
        assert!(matches!(body, Body::Icon(..)));
    });
}

/// What is only online is not opened by looking at it. Only the attribute can
/// be made here, and Windows leaves it as it was when a file has been read.
#[test]
fn a_file_that_is_only_online_is_left_where_it_is() {
    on_stage(|| {
        let mut a = Asker::new("away");
        a.looks.join(start_pictures(&stage::name()));
        let path = a.file("far.txt", b"far away");
        let far = |on: bool| {
            use windows::{core::HSTRING, Win32::Storage::FileSystem::*};
            let is = if on {
                FILE_ATTRIBUTE_OFFLINE
            } else {
                FILE_ATTRIBUTE_NORMAL
            };
            unsafe { SetFileAttributesW(&HSTRING::from(&*path), is).unwrap() }
        };
        far(true);
        a.ask(&path, What::All);
        let Told::Facts(facts) = a.hear() else {
            panic!()
        };
        assert!(facts.is.unwrap().away);
        assert!(a.told.recv_timeout(Duration::from_millis(300)).is_err());
        assert_eq!(a.looks.resting(), 0);
        // Somebody wants to have it. It was read, and is still away as far as
        // Windows says.
        a.ask(&path, What::Fetch);
        assert!(matches!(a.hear(), Told::NotFetched));
        far(false);
        a.ask(&path, What::Fetch);
        assert!(matches!(a.hear(), Told::Facts(f) if !f.is.unwrap().away));
        assert!(matches!(a.hear(), Told::Body(Body::Text(_))));
        let gone = a.dir.0.join("gone.txt");
        a.ask(&gone, What::Fetch);
        assert!(matches!(a.hear(), Told::NotFetched))
    })
}

/// Documents, films and what only others know are looked into elsewhere, and
/// whoever hangs or falls there costs its own preview.
#[test]
fn others_are_asked_in_a_process_of_their_own() {
    on_stage(|| {
        let mut a = Asker::new("others");
        a.looks.join(start_pictures(&stage::name()));
        let paper = pages::sample(&[(300, 400), (600, 300)]);
        let (_, body) = a.look("paper.pdf", &paper);
        let Body::Pages(all) = body else { panic!() };
        assert_eq!(all.len(), 2);
        let path = a.dir.0.join("paper.pdf");
        a.ask(&path, What::Page(1));
        let Told::Page(1, Some(page)) = a.hear() else {
            panic!()
        };
        assert_eq!((page.width, page.height), (400, 200));
        assert_eq!(a.looks.resting(), 1);
        // It is not held: whoever looks at it can throw it away.
        std::fs::remove_file(&path).unwrap();
        a.looks.leave(&a.dir.0);
        assert_eq!(a.looks.resting(), 0);

        for manner in [HANGS_WHEN_ASKED, CRASHES_WHEN_ASKED] {
            let _odd = Odd::new(&[manner]).draws(manner);
            let from = Instant::now();
            let (_, body) = a.look(&format!("{manner}{TYPE}"), &[0, 1, 2, 3]);
            println!("{manner}: {:.0?}", from.elapsed());
            assert!(matches!(body, Body::Icon(..)));
            // The next one has another process.
            let (_, body) = a.look("paper.pdf", &paper);
            assert!(matches!(body, Body::Pages(_)))
        }
        // One that hangs does not keep whoever has gone on to the next.
        let _odd = Odd::new(&[HANGS_WHEN_ASKED]).draws(HANGS_WHEN_ASKED);
        let path = a.file(&format!("again{TYPE}"), &[0, 1, 2, 3]);
        let first = a.ask(&path, What::All);
        assert!(matches!(a.hear(), Told::Facts(_)));
        a.looks.stop(first);
        let from = Instant::now();
        let (_, body) = a.look("code.rs", b"fn main() {}\n");
        assert!(matches!(body, Body::Text(_)));
        assert!(from.elapsed() < Duration::from_millis(500))
    })
}
