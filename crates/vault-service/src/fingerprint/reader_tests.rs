//! The fprintd adapter against the fake fprintd on a private bus: claim,
//! verify "any", a no-match then a match, release; the errors before any
//! claim; a dropped run releases the reader.

use std::time::Duration;

use spectra_rt::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::fake::{Fake, Fprintd as FakeFprintd, private_bus};
use super::reader::{Event, Fprintd, Reader};

async fn next(rx: &mut UnboundedReceiver<Event>) -> Event {
    spectra_rt::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("an event in time")
        .expect("open")
}

fn enrolled() -> Fake {
    Fake {
        reader: true,
        enrolled: vec!["right-index-finger".into()],
        ..Default::default()
    }
}

#[spectra_rt::test]
async fn no_match_listens_again_then_a_match_releases() {
    let Some(bus) = private_bus() else {
        eprintln!("no dbus-daemon on PATH: skipped");
        return;
    };
    let fake = FakeFprintd::start(&bus, enrolled()).await;
    let (tx, mut rx) = unbounded_channel();
    let run = spectra_rt::spawn(Fprintd::at(&bus.address).verify(tx));
    assert!(fake.verifying(true).await);
    fake.status("verify-finger-not-centered", false).await;
    assert_eq!(next(&mut rx).await, Event::Retry("center"));
    fake.status("verify-no-match", true).await;
    assert_eq!(next(&mut rx).await, Event::NoMatch);
    // Stopped and started again, still claimed.
    assert!(fake.verifying(true).await);
    fake.status("verify-match", true).await;
    assert_eq!(next(&mut rx).await, Event::Matched);
    let _ = run.await;
    assert!(fake.released().await);
    assert_eq!(
        fake.calls(),
        [
            "list ",
            "claim ",
            "verify any",
            "stop",
            "verify any",
            "stop",
            "release"
        ]
    );
}

#[spectra_rt::test]
async fn unusable_readers_say_why_and_claim_nothing() {
    let Some(bus) = private_bus() else {
        eprintln!("no dbus-daemon on PATH: skipped");
        return;
    };
    for (fake, why) in [
        (Fake::default(), "no_reader"),
        (
            Fake {
                reader: true,
                ..Default::default()
            },
            "no_fingers",
        ),
        (
            Fake {
                busy: true,
                ..enrolled()
            },
            "busy",
        ),
    ] {
        let f = FakeFprintd::start(&bus, fake).await;
        let (tx, mut rx) = unbounded_channel();
        Fprintd::at(&bus.address).verify(tx).await;
        assert_eq!(next(&mut rx).await, Event::Unavailable(why));
        assert!(!f.fake.lock().unwrap().claimed);
        drop(f);
        spectra_rt::time::sleep(Duration::from_millis(100)).await;
    }
    // No fprintd on the bus at all.
    let (tx, mut rx) = unbounded_channel();
    Fprintd::at(&bus.address).verify(tx).await;
    assert_eq!(next(&mut rx).await, Event::Unavailable("no_service"));
}

#[spectra_rt::test]
async fn a_dropped_run_stops_and_releases() {
    let Some(bus) = private_bus() else {
        eprintln!("no dbus-daemon on PATH: skipped");
        return;
    };
    let fake = FakeFprintd::start(&bus, enrolled()).await;
    let (tx, _rx) = unbounded_channel();
    let run = spectra_rt::spawn(Fprintd::at(&bus.address).verify(tx));
    assert!(fake.verifying(true).await);
    run.abort();
    assert!(fake.released().await, "released after the drop");
    assert!(!fake.fake.lock().unwrap().verifying);
}

#[spectra_rt::test]
async fn present_only_with_a_reader_and_a_finger_and_claims_nothing() {
    let Some(bus) = private_bus() else {
        eprintln!("no dbus-daemon on PATH: skipped");
        return;
    };
    let none = FakeFprintd::start(&bus, Fake::default()).await;
    assert!(!Fprintd::at(&bus.address).present().await, "no reader");
    drop(none);
    let Some(bus) = private_bus() else { return };
    let no_finger = FakeFprintd::start(
        &bus,
        Fake {
            reader: true,
            ..Default::default()
        },
    )
    .await;
    assert!(!Fprintd::at(&bus.address).present().await, "no finger");
    drop(no_finger);
    let Some(bus) = private_bus() else { return };
    let fake = FakeFprintd::start(&bus, enrolled()).await;
    assert!(Fprintd::at(&bus.address).present().await);
    assert_eq!(fake.calls(), ["list "], "asked, never claimed");
}
