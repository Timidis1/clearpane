//! Teams somebody follows: which game to show, and when to ask again. The answers are ESPN's, from the addresses its own pages use.
//! They are not documented, so nothing here relies on a field being there.
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const API: &str = "https://site.api.espn.com/apis/site/v2/sports";
const TABLES: &str = "https://site.api.espn.com/apis/v2/sports";

pub struct League {
    /// The sport and the league, as they stand in an address.
    pub key: &'static str,
    pub name: &'static str,
}
const fn league(key: &'static str, name: &'static str) -> League {
    League { key, name }
}
pub const LEAGUES: &[League] = &[
    league("football/nfl", "NFL"),
    league("basketball/nba", "NBA"),
    league("hockey/nhl", "NHL"),
    league("baseball/mlb", "MLB"),
    league("basketball/wnba", "WNBA"),
    league("soccer/usa.1", "MLS"),
    league("soccer/usa.nwsl", "NWSL"),
    league("soccer/eng.1", "Premier League"),
    league("soccer/eng.2", "Championship"),
    league("soccer/esp.1", "LaLiga"),
    league("soccer/ger.1", "Bundesliga"),
    league("soccer/ita.1", "Serie A"),
    league("soccer/fra.1", "Ligue 1"),
    league("soccer/ned.1", "Eredivisie"),
    league("soccer/por.1", "Primeira Liga"),
    league("soccer/mex.1", "Liga MX"),
    league("soccer/uefa.champions", "Champions League"),
    league("football/college-football", "NCAA Football"),
    league("basketball/mens-college-basketball", "NCAA Basketball"),
    league("basketball/womens-college-basketball", "NCAA Women's Basketball"),
];
pub fn league_name(key: &str) -> &str {
    LEAGUES.iter().find(|l| l.key == key).map_or(key, |l| l.name)
}
fn soccer(league: &str) -> bool {
    league.starts_with("soccer/")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Team {
    pub league: String,
    pub id: String,
    pub name: String,
    pub short: String,
    pub logo: String,
}
impl Team {
    /// A soccer club is the same one in its league, in a cup and in Europe. Elsewhere every league counts its teams from 1.
    pub fn same(&self, o: &Team) -> bool {
        self.id == o.id && (self.league == o.league || soccer(&self.league) && soccer(&o.league))
    }
    pub fn plays(&self, g: &Game) -> bool {
        self.same(&g.home.team) || self.same(&g.away.team)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    Live,
    Over,
    Postponed,
    Cancelled,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub team: Team,
    /// Empty until there is one. After a shoot-out that stands behind it: `2 (4)`.
    pub score: String,
    /// The place in the table of a soccer league, or among the 25 best in college.
    pub rank: Option<u32>,
    /// Won and lost, such as `15-0`. Not in soccer.
    pub record: String,
}
impl Side {
    /// Takes over what the other one knows and this one does not.
    fn learn(&mut self, o: &Side) {
        self.rank = self.rank.or(o.rank);
        if self.record.is_empty() {
            self.record.clone_from(&o.record);
        }
    }
    /// Goals, and those of a shoot-out.
    fn points(&self) -> Option<(i64, Option<i64>)> {
        let (goals, shots) = self.score.split_once(" (").map_or((self.score.as_str(), None), |(g, s)| (g, s.strip_suffix(')')));
        Some((goals.parse().ok()?, shots.and_then(|s| s.parse().ok())))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub league: String,
    /// What the league or the cup is called, for people.
    pub contest: String,
    pub id: String,
    /// Local seconds.
    pub start: i64,
    /// The day is known, the hour is not.
    pub open: bool,
    pub phase: Phase,
    /// How far it is, such as `2nd - 12:34` or `67'`.
    pub note: String,
    pub home: Side,
    pub away: Side,
    pub link: String,
}
impl Game {
    /// In the order the sport is used to: the home team first in soccer, last elsewhere.
    pub fn sides(&self) -> [&Side; 2] {
        if soccer(&self.league) {
            [&self.home, &self.away]
        } else {
            [&self.away, &self.home]
        }
    }
    /// Who won, in the order of `sides`. Nobody has before the end, or in a draw.
    pub fn won(&self) -> Option<[bool; 2]> {
        let [a, b] = self.sides().map(Side::points);
        let ((a, x), (b, y)) = (a?, b?);
        // A shoot-out decides, whatever the goals say: it may have been about two games together.
        let (a, b) = x.zip(y).unwrap_or((a, b));
        (self.phase == Phase::Over && a != b).then_some([a > b, b > a])
    }
}

// What to ask for.

pub fn teams_url(league: &League) -> String {
    format!("{API}/{}/teams?limit=1000", league.key)
}
/// The season of a team. Soccer keeps what is to come apart from what was, and has a place for all cups together.
pub fn season_urls(t: &Team) -> Vec<String> {
    let league = if soccer(&t.league) { "soccer/all" } else { &t.league };
    let url = format!("{API}/{league}/teams/{}/schedule", crate::search::encode(&t.id));
    if soccer(&t.league) {
        vec![format!("{url}?fixture=true"), url]
    } else {
        vec![url]
    }
}
/// One game as it stands now. The scores of a whole league would be ten times as much.
pub fn game_url(league: &str, id: &str) -> String {
    format!("{API}/{league}/scoreboard/{}", crate::search::encode(id))
}
/// The table of a soccer league.
pub fn table_url(league: &str) -> String {
    format!("{TABLES}/{league}/standings")
}

// What comes back.

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().into(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn team(v: &Value, league: &str) -> Option<Team> {
    let first = |keys: &[&str]| keys.iter().map(|k| text(&v[*k])).find(|s| !s.is_empty()).unwrap_or_default();
    let logo = Some(text(&v["logo"])).filter(|l| !l.is_empty()).unwrap_or_else(|| text(&v["logos"][0]["href"]));
    let t = Team {
        league: league.into(),
        id: text(&v["id"]),
        name: first(&["displayName", "name", "location", "abbreviation"]),
        short: first(&["abbreviation", "shortDisplayName", "displayName"]),
        logo: logo.replacen("http://", "https://", 1),
    };
    (!t.id.is_empty() && !t.name.is_empty()).then_some(t)
}
/// Every team of a league.
pub fn teams(json: &str, league: &str) -> Vec<Team> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let all = list(&v["sports"]).flat_map(|s| list(&s["leagues"])).flat_map(|l| list(&l["teams"]));
    all.filter_map(|t| team(&t["team"], league)).collect()
}
/// `2026-12-27T18:00Z`, with or without seconds, in seconds since 1970.
fn time(s: &str) -> Option<i64> {
    let (day, clock) = s.strip_suffix('Z')?.split_once('T')?;
    let mut c = clock.split(':').map(|p| p.get(..2)?.parse::<i64>().ok());
    let (h, m) = (c.next()??, c.next()??);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(Date::parse(day)?.at(h * 60 + m))
}
/// The games in a season, or the one that was asked for; both look much the same.
pub fn games(json: &str, league: &str, to_local: &dyn Fn(i64) -> i64) -> Option<Vec<Game>> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["competitions"].is_array() {
        return game(&v, league, to_local).map(|g| vec![g]);
    }
    Some(v.get("events")?.as_array()?.iter().filter_map(|e| game(e, league, to_local)).collect())
}
fn game(e: &Value, league: &str, to_local: &dyn Fn(i64) -> i64) -> Option<Game> {
    let c = &e["competitions"][0];
    // Only the season of a soccer club says in which contest a game is.
    let slug = e["league"]["slug"].as_str().filter(|s| soccer(league) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)));
    let key = slug.map_or(league.to_string(), |s| format!("soccer/{s}"));
    let league = key.as_str();
    let contest = LEAGUES.iter().find(|l| l.key == league).map_or_else(|| text(&e["league"]["name"]), |l| l.name.into());
    let at = time(e["date"].as_str()?)?;
    let status = if c["status"].is_object() { &c["status"] } else { &e["status"] };
    let kind = &status["type"];
    let phase = match (kind["name"].as_str().unwrap_or(""), kind["state"].as_str().unwrap_or("")) {
        ("STATUS_POSTPONED", _) => Phase::Postponed,
        ("STATUS_CANCELED" | "STATUS_ABANDONED" | "STATUS_FORFEIT", _) => Phase::Cancelled,
        (_, "in") => Phase::Live,
        (_, "post") => Phase::Over,
        _ => Phase::Before,
    };
    let side = |which: &str| {
        let s = list(&c["competitors"]).find(|s| s["homeAway"] == which)?;
        // A number in the scores, and more than that in a season.
        let score = if s["score"].is_object() { &s["score"]["displayValue"] } else { &s["score"] };
        let mut score = if matches!(phase, Phase::Live | Phase::Over) { text(score) } else { String::new() };
        // That stands beside the score, or in it.
        if let Some(shots) = s["shootoutScore"].as_f64().or(s["score"]["shootoutScore"].as_f64()).filter(|_| !score.is_empty()) {
            score += &format!(" ({shots:.0})");
        }
        // 99 is everybody who is not among them.
        let rank = s["curatedRank"]["current"].as_u64().filter(|n| !soccer(league) && (1..=25).contains(n)).map(|n| n as u32);
        // A season and a single game say it in two ways, and a season only about games that are over.
        let total = list(&s["record"]).chain(list(&s["records"])).find(|r| r["type"] == "total").filter(|_| !soccer(league));
        let record = total.map(|r| text(if r["summary"].is_string() { &r["summary"] } else { &r["displayValue"] })).unwrap_or_default();
        let record = if record.len() < 12 && record.bytes().all(|b| b.is_ascii_digit() || b == b'-') { record } else { String::new() };
        Some(Side { team: team(&s["team"], league)?, score, rank, record })
    };
    let link = text(&e["links"][0]["href"]).replacen("http://", "https://", 1);
    let short = text(&kind["shortDetail"]);
    Some(Game {
        league: league.into(),
        contest,
        id: text(&e["id"]),
        start: to_local(at),
        open: c["timeValid"] == false || e["timeValid"] == false,
        phase,
        note: if short.is_empty() { text(&kind["detail"]) } else { short },
        home: side("home")?,
        away: side("away")?,
        link: if link.starts_with("https://") { link } else { String::new() },
    })
    .filter(|g| !g.id.is_empty())
}
/// The places in a table, by the number of the team. Before the first game they mean nothing.
pub fn table(json: &str) -> Vec<(String, u32)> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let place = |e: &Value| {
        let stat = |name: &str| list(&e["stats"]).find(|s| s["name"] == name)?["value"].as_f64();
        let rank = stat("rank").filter(|r| (1.0..1000.0).contains(r) && stat("gamesPlayed") != Some(0.0))?;
        Some((text(&e["team"]["id"]), rank as u32))
    };
    // Some leagues have one for each of their halves.
    std::iter::once(&v).chain(list(&v["children"])).flat_map(|t| list(&t["standings"]["entries"])).filter_map(place).collect()
}
/// Writes the places of one league into its games.
pub fn seat(games: &mut [Game], league: &str, table: &[(String, u32)]) {
    for s in games.iter_mut().filter(|g| g.league == league).flat_map(|g| [&mut g.home, &mut g.away]) {
        s.rank = table.iter().find(|t| t.0 == s.team.id).map(|t| t.1);
    }
}
/// Only the ranks and records of some games, for those that do not have them.
pub fn fill(known: &mut [Game], new: &[Game]) {
    for g in new {
        for k in known.iter_mut().filter(|k| k.id == g.id && k.league == g.league) {
            k.home.learn(&g.home);
            k.away.learn(&g.away);
        }
    }
}
/// What is new takes the place of what was known of the same games.
pub fn merge(known: &mut Vec<Game>, new: Vec<Game>) {
    let mut ended = vec![];
    for mut g in new {
        if let Some(k) = known.iter().find(|k| k.id == g.id && k.league == g.league) {
            g.home.learn(&k.home);
            g.away.learn(&k.away);
            if g.phase == Phase::Over && k.phase != Phase::Over {
                ended.push(g.clone());
            }
        }
        match known.iter_mut().find(|k| k.id == g.id && k.league == g.league) {
            // The answer about one game does not name the cup.
            Some(k) => *k = Game { contest: if g.contest.is_empty() { std::mem::take(&mut k.contest) } else { g.contest.clone() }, ..g },
            None => known.push(g),
        }
    }
    known.sort_by_key(|g| g.start);
    // A result counts for the games to come at once, not only when the seasons are read again.
    for (e, s) in ended.iter().flat_map(|e| [(e, &e.home), (e, &e.away)]).filter(|x| !x.1.record.is_empty()) {
        let later = known.iter_mut().filter(|g| g.phase == Phase::Before && g.start > e.start);
        for k in later.flat_map(|g| [&mut g.home, &mut g.away]).filter(|k| k.team.same(&s.team)) {
            k.record.clone_from(&s.record);
        }
    }
}

// What to show, and when to look again.

/// How long a game can be late, or say nothing, before nobody waits for it any more.
const LATE: i64 = 6 * 3600;
/// Live, or about to be.
fn on(g: &Game, now: i64) -> bool {
    g.phase == Phase::Live || g.phase == Phase::Before && !g.open && (now - LATE..=now + 60).contains(&g.start)
}
/// The games to look at again, by league and number.
pub fn live(games: &[Game], now: i64) -> Vec<(String, String)> {
    games.iter().filter(|g| on(g, now)).map(|g| (g.league.clone(), g.id.clone())).collect()
}
/// The next games of these teams that lack the records, by league and number. One more than `all` lists, for when a game is over.
pub fn lacking(games: &[Game], teams: &[Team], now: i64) -> Vec<(String, String)> {
    let next = teams.iter().flat_map(|t| games.iter().filter(move |g| t.plays(g) && to_come(g, now)).take(3));
    let mut v: Vec<_> = next.filter(|g| !soccer(&g.league) && (g.home.record.is_empty() || g.away.record.is_empty())).map(|g| (g.league.clone(), g.id.clone())).collect();
    v.sort();
    v.dedup();
    v
}
/// The soccer leagues and cups of the games that are listed.
pub fn tables(games: &[Game], teams: &[Team], now: i64) -> Vec<String> {
    let mut v: Vec<_> = all(games, teams, now).iter().filter(|g| soccer(&g.league)).map(|g| g.league.clone()).collect();
    v.sort();
    v.dedup();
    v
}
/// Seconds until the scores can have changed: soon during a game, otherwise when the next one starts.
pub fn pause(games: &[Game], now: i64) -> Option<i64> {
    if games.iter().any(|g| g.phase == Phase::Live) {
        return Some(30);
    }
    if games.iter().any(|g| on(g, now)) {
        return Some(60);
    }
    games.iter().filter(|g| g.phase == Phase::Before && !g.open && g.start > now).map(|g| (g.start - now).max(30)).min()
}

fn to_come(g: &Game, now: i64) -> bool {
    // Of an open one only the day is right.
    g.phase == Phase::Before && if g.open { g.start > now - DAY } else { g.start > now - LATE }
}
/// The games the bar shows in turn. What is live has it to itself. Otherwise, once a game of today is over, those of today and the
/// very next one; before that only the next one.
pub fn turns<'a>(games: &'a [Game], teams: &[Team], now: i64) -> Vec<&'a Game> {
    let mine = || games.iter().filter(|g| teams.iter().any(|t| t.plays(g)));
    let today = |g: &Game| Date::of(g.start).days() == Date::of(now).days();
    let mut v: Vec<_> = mine().filter(|g| g.phase == Phase::Live).collect();
    if v.is_empty() {
        let next = mine().filter(|g| to_come(g, now)).min_by_key(|g| g.start);
        // A game of the evening is still news after midnight.
        v.extend(mine().filter(|g| g.phase == Phase::Over && (today(g) || (now - LATE..=now).contains(&g.start))));
        if !v.is_empty() {
            v.extend(mine().filter(|g| to_come(g, now) && today(g) && next.is_none_or(|n| n.id != g.id || n.league != g.league)));
        }
        v.extend(next);
    }
    v.sort_by_key(|g| (g.start, g.league.as_str(), g.id.as_str()));
    v
}
/// Everything the panel lists: live games, then for each team its last result if that is of today or yesterday, and the next two games.
pub fn all<'a>(games: &'a [Game], teams: &[Team], now: i64) -> Vec<&'a Game> {
    let yesterday = Date::of(now).days() - 1;
    let mut v: Vec<&Game> = vec![];
    for t in teams {
        let mine = || games.iter().filter(|g| t.plays(g));
        v.extend(mine().filter(|g| g.phase == Phase::Live));
        v.extend(mine().filter(|g| g.phase == Phase::Over && Date::of(g.start).days() >= yesterday).max_by_key(|g| g.start));
        v.extend(mine().filter(|g| to_come(g, now) || matches!(g.phase, Phase::Postponed | Phase::Cancelled) && g.start > now - DAY / 2).take(2));
    }
    // Two teams somebody follows may play each other.
    v.sort_by_key(|g| (rank(g), g.start, g.league.as_str(), g.id.as_str()));
    v.dedup_by_key(|g| (g.league.as_str(), g.id.as_str()));
    v
}
fn rank(g: &Game) -> u8 {
    match g.phase {
        Phase::Live => 0,
        Phase::Over => 1,
        _ => 2,
    }
}
/// The teams that go by a name, or by that of their league, the best first.
pub fn find(all: &[Team], query: &str) -> Vec<Team> {
    let mut v: Vec<_> = all.iter().filter_map(|t| Some((crate::search::score(query, &format!("{} {} {}", t.name, t.short, league_name(&t.league)))?, t))).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut found: Vec<Team> = vec![];
    for (_, t) in v {
        // A club that is in Europe too is in two lists.
        if !found.iter().any(|f| f.same(t)) {
            found.push(t.clone());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    const NHL: &str = "hockey/nhl";

    fn t(id: &str) -> Team {
        Team { league: NHL.into(), id: id.into(), name: format!("Team {id}"), short: id.into(), logo: String::new() }
    }
    fn g(id: &str, home: &str, away: &str, start: i64, phase: Phase) -> Game {
        let side = |x: &str| Side { team: t(x), score: String::new(), rank: None, record: String::new() };
        Game { league: NHL.into(), contest: "NHL".into(), id: id.into(), start, open: false, phase, note: String::new(), home: side(home), away: side(away), link: String::new() }
    }
    const NOW: i64 = 1_798_000_000;

    #[test]
    fn reads_teams() {
        let j = r#"{"sports":[{"leagues":[{"teams":[{"team":{"id":"10","abbreviation":"MTL","displayName":"Montreal Canadiens","logos":[{"href":"http://a.espncdn.com/i/teamlogos/nhl/500/mtl.png"}]}},{"team":{"displayName":"Nobody"}}]}]}]}"#;
        let v = teams(j, NHL);
        assert_eq!(v, [Team { league: NHL.into(), id: "10".into(), name: "Montreal Canadiens".into(), short: "MTL".into(), logo: "https://a.espncdn.com/i/teamlogos/nhl/500/mtl.png".into() }]);
        assert!(teams("{}", NHL).is_empty() && teams("x", NHL).is_empty());
        assert_eq!(find(&v, "canad").len(), 1);
        assert_eq!(find(&v, "nhl mtl").len(), 1);
        assert!(find(&v, "boston").is_empty());
    }
    #[test]
    fn reads_scores_and_seasons() {
        let event = |state: &str, name: &str, a: &str, b: &str| {
            format!(
                r#"{{"events":[{{"id":"401","date":"2026-12-28T00:30Z","links":[{{"href":"https://www.espn.com/x"}}],"competitions":[{{"competitors":[
                {{"homeAway":"home","score":{a},"team":{{"id":"10","abbreviation":"MTL","displayName":"Montreal Canadiens","logo":"https://a.espncdn.com/m.png"}}}},
                {{"homeAway":"away","score":{b},"team":{{"id":"21","abbreviation":"TOR","displayName":"Toronto Maple Leafs"}}}}],
                "status":{{"type":{{"state":"{state}","name":"{name}","shortDetail":"2nd - 12:34"}}}}}}]}}]}}"#
            )
        };
        let one = |j: String| games(&j, NHL, &|x| x - 3600).unwrap().remove(0);
        let x = one(event("in", "STATUS_IN_PROGRESS", "\"3\"", "\"2\""));
        assert_eq!((x.phase, x.home.score.as_str(), x.away.score.as_str(), x.note.as_str()), (Phase::Live, "3", "2", "2nd - 12:34"));
        assert_eq!((x.start, x.contest.as_str()), (Date::new(2026, 12, 27).at(23 * 60 + 30), "NHL"));
        assert_eq!(x.sides().map(|s| s.team.short.as_str()), ["TOR", "MTL"]);
        let x = one(event("post", "STATUS_FINAL", r#"{"value":4,"displayValue":"4"}"#, r#"{"displayValue":"1"}"#));
        assert_eq!((x.phase, x.home.score.as_str(), x.away.score.as_str()), (Phase::Over, "4", "1"));
        // The scores have a 0 for everybody before it starts.
        let x = one(event("pre", "STATUS_SCHEDULED", "\"0\"", "\"0\""));
        assert_eq!((x.phase, x.home.score.as_str()), (Phase::Before, ""));
        assert_eq!(one(event("post", "STATUS_POSTPONED", "0", "0")).phase, Phase::Postponed);
        assert!(games("{}", NHL, &|x| x).is_none());
        assert_eq!(games(r#"{"events":[]}"#, NHL, &|x| x), Some(vec![]));
    }
    #[test]
    fn a_club_is_the_same_one_in_every_cup() {
        let club = |league: &str| Team { league: league.into(), ..t("359") };
        let j = r#"{"id":"7","date":"2027-01-09T15:00Z","league":{"slug":"eng.fa","name":"English FA Cup"},"competitions":[{"competitors":[
            {"homeAway":"home","team":{"id":"359","displayName":"Arsenal"}},{"homeAway":"away","team":{"id":"1","displayName":"Town"}}]}]}"#;
        let mut v = games(&format!(r#"{{"events":[{j}]}}"#), "soccer/eng.1", &|x| x).unwrap();
        assert_eq!((v[0].league.as_str(), v[0].contest.as_str()), ("soccer/eng.fa", "English FA Cup"));
        assert!(club("soccer/eng.1").plays(&v[0]) && !club(NHL).plays(&v[0]));
        // The answer about one game has no list around it and does not name the cup.
        let one = games(&j.replace("league", "x"), "soccer/eng.fa", &|x| x).unwrap();
        assert_eq!((one.len(), one[0].contest.as_str()), (1, ""));
        merge(&mut v, one);
        assert_eq!((v.len(), v[0].contest.as_str()), (1, "English FA Cup"));
        assert_eq!(find(&[club("soccer/eng.1"), club("soccer/uefa.champions")], "team").len(), 1);
        // Everywhere else the same number is another team.
        assert!(!Team { league: "football/nfl".into(), ..t("2") }.same(&Team { league: "football/college-football".into(), ..t("2") }));
    }
    #[test]
    fn knows_who_won() {
        let over = |a: &str, b: &str| {
            let mut x = g("1", "h", "a", NOW, Phase::Over);
            (x.away.score, x.home.score) = (a.into(), b.into());
            x
        };
        assert_eq!(over("16", "41").won(), Some([false, true]));
        assert_eq!(over("9", "10").won(), Some([false, true]));
        assert_eq!(over("1", "1").won(), None);
        assert_eq!(over("", "").won(), None);
        assert_eq!(over("2 (3)", "2 (2)").won(), Some([true, false]));
        assert_eq!(Game { phase: Phase::Live, ..over("16", "41") }.won(), None);
        // A season and a single game say it in two ways.
        let j = r#"{"id":"7","date":"2027-01-09T15:00Z","competitions":[{"status":{"type":{"state":"post","name":"STATUS_FINAL_PEN"}},"competitors":[
            {"homeAway":"home","score":"2","shootoutScore":2,"team":{"id":"1","displayName":"A"}},
            {"homeAway":"away","score":{"displayValue":"2","shootoutScore":3.0},"team":{"id":"2","displayName":"B"}}]}]}"#;
        let x = games(j, "soccer/eng.fa", &|x| x).unwrap().remove(0);
        assert_eq!((x.home.score.as_str(), x.away.score.as_str(), x.won()), ("2 (2)", "2 (3)", Some([false, true])));
    }
    #[test]
    fn reads_ranks_and_records() {
        let j = r#"{"id":"7","date":"2027-01-09T15:00Z","competitions":[{"competitors":[
            {"homeAway":"home","curatedRank":{"current":6},"records":[{"type":"home","summary":"9-0"},{"type":"total","summary":"15-0"}],"team":{"id":"99","displayName":"A"}},
            {"homeAway":"away","curatedRank":{"current":99},"record":[{"type":"total","displayValue":"3-8"}],"team":{"id":"2","displayName":"B"}}]}]}"#;
        let one = |league: &str| games(j, league, &|x| x).unwrap().remove(0);
        let x = one("basketball/womens-college-basketball");
        assert_eq!([(x.home.rank, x.home.record.as_str()), (x.away.rank, x.away.record.as_str())], [(Some(6), "15-0"), (None, "3-8")]);
        // Soccer has its table for that.
        let mut v = vec![one("soccer/eng.1"), one("soccer/eng.fa")];
        assert_eq!((v[0].home.rank, v[0].home.record.as_str()), (None, ""));
        let entry = |id: u32, rank: u32, played: u32| format!(r#"{{"team":{{"id":"{id}"}},"stats":[{{"name":"gamesPlayed","value":{played}.0}},{{"name":"rank","value":{rank}.0}}]}}"#);
        let t = table(&format!(r#"{{"children":[{{"standings":{{"entries":[{}]}}}},{{"standings":{{"entries":[{},{}]}}}}]}}"#, entry(99, 2, 17), entry(2, 11, 17), entry(3, 1, 0)));
        assert_eq!(t, [("99".to_string(), 2), ("2".to_string(), 11)]);
        assert!(table("{}").is_empty() && table("x").is_empty());
        seat(&mut v, "soccer/eng.1", &t);
        assert_eq!(v.iter().map(|g| (g.home.rank, g.away.rank)).collect::<Vec<_>>(), [(Some(2), Some(11)), (None, None)]);
        assert_eq!(table_url("soccer/eng.1"), "https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings");
    }
    #[test]
    fn keeps_records_up_to_date() {
        let with = |mut x: Game, home: &str, away: &str| {
            (x.home.record, x.away.record) = (home.into(), away.into());
            x
        };
        let next = |id: &str, n: i64| g(id, "a", "c", NOW + n * DAY, Phase::Before);
        let mut v = vec![with(g("1", "a", "b", NOW, Phase::Live), "4-1", "2-3"), next("2", 1), next("3", 2), next("4", 3), next("5", 4)];
        let asked = lacking(&v, &[t("a"), t("c")], NOW);
        assert_eq!(asked.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["2", "3", "4"]);
        fill(&mut v, &[Game { start: 0, ..with(next("2", 1), "4-1", "0-5") }]);
        assert_eq!((v[1].start, v[1].home.record.as_str(), v[1].away.record.as_str()), (NOW + DAY, "4-1", "0-5"));
        // An answer that does not name them takes nothing away.
        merge(&mut v, vec![g("1", "a", "b", NOW, Phase::Live)]);
        assert_eq!(v[0].home.record, "4-1");
        merge(&mut v, vec![with(g("1", "a", "b", NOW, Phase::Over), "5-1", "2-4")]);
        assert_eq!((v[1].home.record.as_str(), v[1].away.record.as_str()), ("5-1", "0-5"));
    }
    #[test]
    fn asks_the_right_addresses() {
        assert_eq!(season_urls(&t("10")), [format!("{API}/hockey/nhl/teams/10/schedule")]);
        let club = Team { league: "soccer/eng.1".into(), ..t("359") };
        assert_eq!(season_urls(&club), [format!("{API}/soccer/all/teams/359/schedule?fixture=true"), format!("{API}/soccer/all/teams/359/schedule")]);
        assert_eq!(game_url(NHL, "401"), format!("{API}/hockey/nhl/scoreboard/401"));
    }
    #[test]
    fn the_bar_takes_turns() {
        let teams = [t("a"), t("b")];
        // Noon, so that a few hours either way are the same day.
        let noon = Date::of(NOW).at(12 * 60);
        let h = |id: &str, team: &str, hours: i64, phase| g(id, team, "x", noon + hours * 3600, phase);
        let ids = |v: &[Game], now: i64| turns(v, &teams, now).iter().map(|g| g.id.clone()).collect::<Vec<_>>().join(" ");
        let (over, over2) = (h("1", "a", -5, Phase::Over), h("2", "b", -4, Phase::Over));
        let (live, live2) = (h("3", "a", -1, Phase::Live), h("4", "b", -2, Phase::Live));
        let (soon, late) = (h("5", "a", 2, Phase::Before), h("6", "b", 5, Phase::Before));
        let (tomorrow, after) = (h("7", "a", 26, Phase::Before), h("8", "b", 27, Phase::Before));
        let old = h("0", "a", -30, Phase::Over);
        let all = |v: &[&Game]| v.iter().map(|g| (*g).clone()).collect::<Vec<_>>();
        // What is live has the bar to itself, and shares it only with what is live too.
        assert_eq!(ids(&all(&[&old, &over, &live, &soon, &tomorrow]), noon), "3");
        assert_eq!(ids(&all(&[&over, &live, &live2, &soon]), noon), "4 3");
        // Nothing has been played today: only the next one, however many follow.
        assert_eq!(ids(&all(&[&old, &soon, &late, &tomorrow]), noon), "5");
        assert_eq!(ids(&all(&[&old, &tomorrow, &after]), noon), "7");
        // Between two games of a day, and after the last one.
        assert_eq!(ids(&all(&[&old, &over, &soon, &late, &tomorrow]), noon), "1 5 6");
        assert_eq!(ids(&all(&[&old, &over, &over2, &tomorrow, &after]), noon), "1 2 7");
        assert_eq!(ids(&all(&[&over, &over2]), noon), "1 2");
        // Half an hour after midnight the evening is not forgotten, in the morning it is.
        let evening = [h("9", "a", 9, Phase::Over), h("10", "b", 30, Phase::Before)];
        assert_eq!(ids(&evening, noon + 12 * 3600 + 1800), "9 10");
        assert_eq!(ids(&evening, noon + 20 * 3600), "10");
        // One that was called off is not played, and those of others do not count.
        assert_eq!(ids(&[h("11", "a", -2, Phase::Postponed), g("12", "x", "y", noon, Phase::Live)], noon), "");
    }
    #[test]
    fn asks_often_only_during_a_game() {
        assert_eq!(pause(&[], NOW), None);
        assert_eq!(pause(&[g("1", "a", "b", NOW - 3600, Phase::Live)], NOW), Some(30));
        assert_eq!(pause(&[g("1", "a", "b", NOW + 7200, Phase::Before)], NOW), Some(7200));
        assert_eq!(pause(&[g("1", "a", "b", NOW - 600, Phase::Before)], NOW), Some(60));
        // One that never started, or is over, keeps nobody awake.
        assert_eq!(pause(&[g("1", "a", "b", NOW - DAY, Phase::Before), g("2", "a", "b", NOW - 600, Phase::Over)], NOW), None);
        let open = Game { open: true, ..g("1", "a", "b", NOW + 10, Phase::Before) };
        assert_eq!(pause(&[open], NOW), None);
        assert_eq!(live(&[g("1", "a", "b", NOW, Phase::Live), g("2", "c", "d", NOW + DAY, Phase::Before)], NOW), [(NHL.to_string(), "1".to_string())]);
    }
    #[test]
    fn lists_a_game_between_two_favourites_once() {
        let v = [
            g("1", "a", "b", NOW - DAY, Phase::Over),
            g("2", "a", "b", NOW - 60, Phase::Live),
            g("3", "a", "x", NOW + DAY, Phase::Before),
            g("4", "b", "x", NOW + DAY, Phase::Before),
            g("5", "a", "x", NOW + 2 * DAY, Phase::Before),
            g("6", "a", "x", NOW + 3 * DAY, Phase::Before),
        ];
        let ids: Vec<_> = all(&v, &[t("a"), t("b")], NOW).iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["2", "1", "3", "4", "5"]);
    }
    #[test]
    fn lists_results_until_the_end_of_the_next_day() {
        let evening = Date::of(NOW).at(20 * 60);
        let v = [g("1", "a", "x", evening, Phase::Over)];
        let listed = |now: i64| all(&v, &[t("a")], now).len();
        let midnight = evening + 4 * 3600;
        assert_eq!([evening + 3 * 3600, midnight, midnight + DAY - 1, midnight + DAY].map(listed), [1, 1, 1, 0]);
    }
    #[test]
    fn newer_scores_replace_older_ones() {
        let mut v = vec![g("1", "a", "b", NOW, Phase::Before)];
        merge(&mut v, vec![g("0", "a", "c", NOW - DAY, Phase::Over), g("1", "a", "b", NOW, Phase::Live)]);
        assert_eq!(v.iter().map(|g| (g.id.as_str(), g.phase)).collect::<Vec<_>>(), [("0", Phase::Over), ("1", Phase::Live)]);
    }
}
