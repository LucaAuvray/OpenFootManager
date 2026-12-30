// Un greffon : un écran de plus dans le menu, et des commentaires dans le fil d'actualités.
// Il lit le jeu par les fonctions décrites dans docs/CONTENT-FORMAT.md et ne peut rien y changer.

// Les écrans du menu.
fn screens() {
    [#{ id: "buteurs", title: "Course aux buts" }]
}

// Le contenu d'un écran : une liste de blocs. « arg » est ce qu'un lien a donné ; ici, une division.
fn screen(id, arg) {
    let leagues = competitions().filter(|c| c.kind == "league");
    let mine = if my_club() == () { () } else { club(my_club()).competition };
    let shown = leagues[0];
    for league in leagues {
        if arg == league.id.to_string() || arg == "" && league.id == mine {
            shown = league;
        }
    }

    let best = stats(shown.id).filter(|s| s.goals > 0);
    best.sort(|a, b| if a.goals != b.goals { b.goals - a.goals } else { a.minutes - b.minutes });
    let rows = [];
    let marked = [];
    for s in best {
        if rows.len() == 20 { break; }
        if s.club == my_club() { marked.push(rows.len()); }
        rows.push([
            rows.len() + 1,
            #{ text: s.name, player: s.player },
            #{ text: s.club_name, club: s.club },
            s.goals,
            s.matches,
            #{ text: decimal(s.goals * 100 / s.matches, 2), key: s.goals * 100 / s.matches },
            #{ text: s.minutes / s.goals + " min", key: s.minutes / s.goals },
        ]);
    }

    let blocks = [#{ heading: shown.name }];
    if rows.len() == 0 {
        blocks.push(#{ lines: ["Personne n'a encore marqué cette saison."] });
    } else {
        blocks.push(#{ bars: bars(best) });
        blocks.push(#{ table: #{
            columns: [
                #{ title: "", number: true },
                "Joueur",
                "Club",
                #{ title: "Buts", number: true },
                #{ title: "Matchs", number: true },
                #{ title: "Par match", number: true, hint: "Buts par match joué" },
                #{ title: "Un but toutes les", number: true },
            ],
            rows: rows,
            marked: marked,
        } });
    }
    let others = leagues.filter(|l| l.id != shown.id);
    blocks.push(#{ heading: "Autres championnats" });
    blocks.push(#{ lines: others.map(|l| #{ text: l.name + ", " + l.nation, screen: "buteurs", arg: l.id }) });
    blocks
}

// Les cinq premiers, comparés au meilleur.
fn bars(best) {
    let out = [];
    for s in best {
        if out.len() == 5 { break; }
        out.push(#{ label: s.name, value: s.goals, max: best[0].goals, tone: "accent" });
    }
    out
}

// Appelée pour chaque actualité du club : rien, un texte, ou un texte avec un lien, un ton et l'arrêt des jours.
fn on_event(event) {
    if event.kind == "big_win" {
        return #{ text: "Les phares de l'archipel s'allument pour fêter ça.", tone: "good", game: event.game };
    }
    if event.kind == "injury" && event.player != () {
        let p = player(event.player);
        if p.goals >= 10 {
            return #{ text: p.name + " était à " + p.goals + " buts : il faudra marquer sans lui.", tone: "bad", player: p.id, stop: true };
        }
    }
}
