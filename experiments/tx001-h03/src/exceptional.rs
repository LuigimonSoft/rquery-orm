//! Separate, redacted exceptional completion report. Diagnostic only:
//! even a verified report cannot establish remote closure or authorization.
use super::*;
use super::journal::{BlockingDisposition, Journal, Outcome, PrimaryCause};
use super::operations::{AttemptState, Progress, SessionProgress, TerminalAttempt};
use super::supervision::CaptureRun;

const FILE: &str = "exceptional.v1";
const LIMIT: usize = 8192;
const HEADER: &str = "h03-exceptional-v1\n";
const COMMON: &[&str] = &["run","engine","candidate","fixture","journal-sequence","journal-tip",
    "journal-work","journal-retired","completion","primary","persistence-error","persistence-work",
    "terminal","terminal-error","terminal-work","cancel-at-owner-return"];
const SESSION: &[&str] = &["failure","local","transport","tls-setup","tcp-connect","driver-connect",
    "basic-observation","transport-observation","local-release-observed","transport-wait"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Anchor {
    pub sequence: usize,
    pub tip: Digest,
    pub work: BlockingDisposition,
    pub retired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnchorMatch {
    Unavailable, NotVerified, ExactStructuralPrefix, PrefixWithSuffix, PrefixWithCorruption,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WriteDisposition {
    NotRequired,
    Failed { kind: io::ErrorKind, work: BlockingDisposition },
    Written { digest: Digest },
}

fn work(w: BlockingDisposition) -> &'static str {
    match w { BlockingDisposition::NotStarted => "not-started",
        BlockingDisposition::Joined => "joined", BlockingDisposition::Unconfirmed => "unconfirmed" }
}
fn parse_work(s: &str) -> io::Result<BlockingDisposition> {
    match s { "not-started" => Ok(BlockingDisposition::NotStarted), "joined" => Ok(BlockingDisposition::Joined),
        "unconfirmed" => Ok(BlockingDisposition::Unconfirmed), _ => Err(invalid()) }
}
// Stable redacted categories, never raw OS or driver error strings.
// Unlisted ErrorKind values remain distinct in the original in-memory result.
fn error_kind(k: io::ErrorKind) -> &'static str {
    use io::ErrorKind::*;
    match k { NotFound => "not-found", PermissionDenied => "permission-denied",
        AlreadyExists => "already-exists", InvalidInput => "invalid-input",
        InvalidData => "invalid-data", TimedOut => "timed-out", Interrupted => "interrupted",
        UnexpectedEof => "unexpected-eof", WriteZero => "write-zero", Other => "other",
        _ => "other-unclassified" }
}
fn valid_error(s: &str) -> bool {
    matches!(s, "not-found"|"permission-denied"|"already-exists"|"invalid-input"|"invalid-data"|
        "timed-out"|"interrupted"|"unexpected-eof"|"write-zero"|"other"|"other-unclassified")
}
fn attempt(a: AttemptState) -> String {
    match a {
        AttemptState::NotReached => "not-reached".into(),
        AttemptState::CancelledBeforePoll => "cancelled-before-poll".into(),
        AttemptState::DeadlineBeforePoll => "deadline-before-poll".into(),
        AttemptState::StartedUnconfirmed => "started-unconfirmed".into(),
        AttemptState::ReturnedOk => "returned-ok".into(),
        AttemptState::ReturnedLateOk => "returned-late-ok".into(),
        AttemptState::ReturnedError(e) => format!("returned-error:{}", failure(e)),
        AttemptState::ReturnedLateError(e) => format!("returned-late-error:{}", failure(e)),
    }
}
fn valid_failure(s: &str) -> bool { s != "none-recorded" && valid_value("failure",s) }
fn valid_attempt(s: &str) -> bool {
    matches!(s,"not-reached"|"cancelled-before-poll"|"deadline-before-poll"|
        "started-unconfirmed"|"returned-ok"|"returned-late-ok")
        || s.strip_prefix("returned-error:").or_else(|| s.strip_prefix("returned-late-error:"))
            .is_some_and(valid_failure)
}
fn primary(p: Option<PrimaryCause>) -> String {
    match p { None => "none-recorded".into(), Some(PrimaryCause::Persistence) => "persistence".into(),
        Some(PrimaryCause::Capture(r,f)) => format!("{}:{}",role(r),failure(f)) }
}
fn valid_primary(s: &str) -> bool {
    matches!(s,"none-recorded"|"unavailable"|"persistence") ||
        s.split_once(':').is_some_and(|(r,f)|matches!(r,"dedicated"|"observer") && valid_failure(f))
}
fn fixture_digest(f: &Fixture) -> io::Result<Digest> {
    if f.run.0 == [0;32] || f.candidate_sha == [0;20] { return Err(invalid()); }
    sha256(format!("h03-exceptional-fixture-v1\n{}", manifest_bytes(f,Digest([0;32]),0)).as_bytes())
}
fn keys() -> Vec<String> {
    let mut out: Vec<_> = COMMON.iter().map(|s|s.to_string()).collect();
    for r in ["dedicated","observer"] {
        out.extend(SESSION.iter().map(|s|format!("{r}.{s}")));
    }
    out
}
fn session_values(o: Outcome, p: &SessionProgress) -> Vec<String> {
    vec![o.failure.map(failure).unwrap_or("none-recorded").into(),
        o.local.map(local).unwrap_or_else(||"unavailable".into()),
        o.transport.map(transport).unwrap_or_else(||"unavailable".into()),
        attempt(p.tls_setup),attempt(p.tcp_connect),attempt(p.driver_connect),
        attempt(p.basic_observation),attempt(p.transport_observation),
        boolean(p.local_released),attempt(p.transport_wait)]
}
struct Snapshot { values: Vec<String> }
impl Snapshot {
fn new(result: &CaptureRun, p: &Progress) -> Self {
    let (completion, cause, persistence, persistence_work, first, second) = match result {
        CaptureRun::Cancelled(x) => ("cancelled",primary(x.primary),x.persistence,
            Some(x.persistence_work),x.dedicated,x.observer),
        CaptureRun::DeadlineInterrupted(x) => ("deadline-interrupted",primary(x.primary),x.persistence,
            Some(x.persistence_work),x.dedicated,x.observer),
        CaptureRun::Finished(Err(x)) => ("coordination-error",primary(Some(x.primary)),Some(x.persistence),
            Some(x.persistence_work),x.dedicated,x.observer),
        CaptureRun::Finished(Ok(x)) => ("pair-returned","unavailable".into(),None,None,
            Outcome::from(&x.dedicated),Outcome::from(&x.observer)),
    };
    let (terminal, terminal_error, terminal_work) = match p.terminal {
        TerminalAttempt::NotAttempted => ("not-attempted","unavailable","unavailable"),
        TerminalAttempt::ReturnedOk => ("returned-ok","unavailable","unavailable"),
        TerminalAttempt::Failed {kind,work:w} => ("failed",error_kind(kind),work(w)),
    };
    let mut values = vec![completion.into(),cause,persistence.map(error_kind).unwrap_or("unavailable").into(),
        persistence_work.map(work).unwrap_or("unavailable").into(),terminal.into(),terminal_error.into(),
        terminal_work.into(),boolean(p.cancellation_at_owner_return)];
    values.extend(session_values(first,&p.dedicated));
    values.extend(session_values(second,&p.observer));
    Self {values}
}
fn render(&self,f:&Fixture,a:Anchor)->io::Result<Vec<u8>> {
    let mut values=vec![hex(&f.run.0),engine(f.engine).into(),hex(&f.candidate_sha),
        hex(&fixture_digest(f)?.0),a.sequence.to_string(),hex(&a.tip.0),work(a.work).into(),boolean(a.retired)];
    values.extend(self.values.iter().cloned());
    let mut output = HEADER.to_owned();
    for (i,(k,v)) in keys().iter().zip(values.iter()).enumerate() {
        writeln!(&mut output,"{}\t{}\t{}",i+1,k,v).expect("String write");
    }
    Ok(output.into_bytes())
}
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DiagnosticFieldRef {
    pub run: Digest, pub engine: Engine, pub file: Digest, pub sequence: usize,
}

#[derive(Debug)]
pub(crate) struct VerifiedDiagnostic {
    fixture: Fixture,
    digest: Digest,
    fields: Vec<(String,String)>,
    pub anchor: Anchor,
    pub anchor_match: AnchorMatch,
}
impl VerifiedDiagnostic {
    pub(crate) fn field(&self,key: &str) -> Option<(&str,DiagnosticFieldRef)> {
        self.fields.iter().enumerate().find(|(_, (k,_))|k==key)
            .map(|(i,(_,v))|(v.as_str(),DiagnosticFieldRef {
                run:self.fixture.run,engine:self.fixture.engine,file:self.digest,sequence:i+1 }))
    }
}

fn decode(bytes: &[u8], fixture: &Fixture) -> io::Result<(Anchor,Vec<(String,String)>)> {
    if bytes.len()>LIMIT {return Err(invalid());}
    let original = std::str::from_utf8(bytes).map_err(|_|invalid())?;
    let body = original.strip_prefix(HEADER).ok_or_else(invalid)?;
    if !body.ends_with('\n') || body.contains('\r') {return Err(invalid());}
    let ks = keys();
    let lines: Vec<_> = body.split_terminator('\n').collect();
    if lines.len()!=ks.len(){return Err(invalid());}
    let mut fields = Vec::with_capacity(ks.len());
    for (i,(line,key)) in lines.iter().zip(ks.iter()).enumerate() {
        let v:Vec<_> = line.split('\t').collect();
        if v.len()!=3 || v[0]!=(i+1).to_string() || v[1]!=key {return Err(invalid());}
        fields.push((key.clone(),v[2].to_owned()));
    }
    let val = |i:usize| fields[i].1.as_str();
    if val(0)!=hex(&fixture.run.0) || val(1)!=engine(fixture.engine)
        || val(2)!=hex(&fixture.candidate_sha) || val(3)!=hex(&fixture_digest(fixture)?.0) {
        return Err(invalid());
    }
    let sequence = val(4).parse::<usize>().map_err(|_|invalid())?;
    let tip = parse_digest(val(5))?;
    if !(1..=32).contains(&sequence) || val(4)!=sequence.to_string() || tip.0==[0;32] {return Err(invalid());}
    let bool_token = |v:&str|matches!(v,"true"|"false");
    if !bool_token(val(7)) || !bool_token(val(15)) || !valid_primary(val(9))
        || !matches!(val(8),"cancelled"|"deadline-interrupted"|"coordination-error"|"pair-returned")
        || !(val(10)=="unavailable" || valid_error(val(10)))
        || !(val(11)=="unavailable" || parse_work(val(11)).is_ok()) {return Err(invalid());}
    match val(12) {
        "not-attempted"|"returned-ok" if val(13)=="unavailable" && val(14)=="unavailable" => {},
        "failed" if valid_error(val(13)) && parse_work(val(14)).is_ok() => {},
        _ => return Err(invalid()),
    }
    // Distinguish unreported primary/work on a returned pair from recorded absence.
    if val(8)=="pair-returned" {
        if val(9)!="unavailable" || val(10)!="unavailable" || val(11)!="unavailable" {return Err(invalid());}
    } else if val(9)=="unavailable" || val(11)=="unavailable"
        || (val(8)=="coordination-error" && (val(9)=="none-recorded" || val(10)=="unavailable")) {
        return Err(invalid());
    }
    for offset in [COMMON.len(), COMMON.len()+SESSION.len()] {
        if !valid_value("failure",val(offset))
            || !matches!(val(offset+1),"released"|"unconfirmed"|"unavailable")
            || !matches!(val(offset+2),"closed-observed"|"unconfirmed"|"unavailable")
            || !(3..=7).all(|i|valid_attempt(val(offset+i)))
            || !bool_token(val(offset+8)) || !valid_attempt(val(offset+9)) {return Err(invalid());}
    }
    let anchor=Anchor{sequence,tip,work:parse_work(val(6))?,retired:val(7)=="true"};
    Ok((anchor,fields))
}

// Independently supplied expected digest is mandatory. All fields and
// references are derived from the same verified byte buffer.
pub(crate) fn verify(directory:&Path, journal_directory:&Path, fixture:&Fixture,
    expected:Digest) -> io::Result<VerifiedDiagnostic> {
    if expected.0==[0;32] {return Err(invalid());}
    let bytes=read_bounded(&directory.join(FILE))?;
    if bytes.len()>LIMIT || sha256(&bytes)?!=expected {return Err(invalid());}
    let (anchor,fields)=decode(&bytes,fixture)?;
    let anchor_match=journal::inspect_diagnostic_anchor(journal_directory,fixture,&anchor);
    Ok(VerifiedDiagnostic{fixture:*fixture,digest:expected,fields,anchor,anchor_match})
}
pub(crate) fn verify_reference(directory:&Path,journal_directory:&Path,fixture:&Fixture,
    expected:Digest,reference:&DiagnosticFieldRef,key:&str,value:&str)->io::Result<()> {
    let report=verify(directory,journal_directory,fixture,expected)?;
    match report.field(key) {
        Some((v,r)) if v==value && &r==reference => Ok(()),
        _ => Err(invalid()),
    }
}

fn write(directory:&Path,bytes:&[u8],fixture:&Fixture)->io::Result<Digest> {
    decode(bytes,fixture)?;
    let digest=sha256(bytes)?;
    let mut builder=DirBuilder::new();
    #[cfg(unix)] {use std::os::unix::fs::DirBuilderExt; builder.mode(0o700);}
    check_worker_deadline()?;
    builder.create(directory)?;
    journal::sync_directory(directory.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
    write_new(&directory.join(FILE),bytes)?;
    journal::sync_directory(directory)?;
    if read_bounded(&directory.join(FILE))?!=bytes {return Err(invalid());}
    check_worker_deadline()?;
    Ok(digest)
}

fn required(result:&CaptureRun,p:&Progress)->bool {
    if p.cancellation_at_owner_return {return true;}
    match result {
        CaptureRun::Finished(Ok(pair)) => [&pair.dedicated,&pair.observer].iter().any(|c|
            c.failure.is_some() || c.local!=Some(LocalDisposition::Released)
                || c.transport!=Some(TransportDisposition::ClosedObserved)),
        _=>true,
    }
}
// Only after owner settlement, use the remaining original budget and a
// separate worker. A late worker cannot modify the journal or the returned
// capture result. Absence/timeout is not evidence of a successful close.
pub(crate) async fn persist(journal:&Journal,result:&CaptureRun,p:&Progress)->WriteDisposition {
    if !required(result,p) {return WriteDisposition::NotRequired;}
    let Some(budget)=journal.budget() else {
        return WriteDisposition::Failed{kind:io::ErrorKind::InvalidInput,work:BlockingDisposition::NotStarted};
    };
    let deadline=budget.journal_deadline(0);
    if budget.now()>=deadline {
        return WriteDisposition::Failed{kind:io::ErrorKind::TimedOut,work:BlockingDisposition::NotStarted};
    }
    let directory=match journal.diagnostic_path(){
        Ok(dir)=>dir,Err(e)=>return WriteDisposition::Failed{kind:e.kind(),work:BlockingDisposition::NotStarted}
    };
    let fixture=journal.diagnostic_fixture();
    let anchor=journal.diagnostic_anchor();
    // Snapshot fields in memory without hashing or filesystem I/O on the
    // owner. The worker hashes the fixture and performs all storage work.
    let snapshot=Snapshot::new(result,p);
    let worker=tokio::task::spawn_blocking(move ||with_worker_deadline(deadline,||{
        let bytes=snapshot.render(&fixture,anchor)?;
        write(&directory,&bytes,&fixture)
    }));
    let (out,work)=journal::wait_worker(deadline,worker).await;
    match out {Ok(digest)=>WriteDisposition::Written{digest},
        Err(e)=>WriteDisposition::Failed{kind:e.kind(),work}}
}
