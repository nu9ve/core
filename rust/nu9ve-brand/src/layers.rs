//! How a DNA is reused: layers with `extends`, resolved into one effective DNA.
//!
//! A brand is defined once. A collection (a campaign, a season, a drop) extends it with its own sub-palette,
//! motif or copy; a design (a post, a shirt, one piece) extends the collection or the brand with what only it
//! needs. Designs keep references, never copies: change the brand and every layer below follows.
//!
//! Merge rules (contracts/nu9ve-brand-v1.md §1.1):
//! - colors, typography and logos merge by id; the lower layer wins. Replacing a token inherited from a higher
//!   scope is allowed and reported (`token_overridden`); a sub-brand (brand over brand) replaces silently.
//! - modes merge per mode and per color.
//! - rules merge by id. A lower scope adds rules but never replaces one from a higher scope (`rule_override_denied`,
//!   the higher one stays): the brand governs. Within the same scope a rule may be replaced.
//!
//! Collaborations (`with`, gathered along the chain): each partner brand resolves on its own line and comes in
//! under its id. Its tokens are `partner/id` (`acme/ink`), its logos `partner/logo`, and its rules apply as
//! `partner/rule`: one brand never relaxes another's. A partner's own collaborations do not come along.

use crate::dna::{Dna, RuleCheck, Scope};
use crate::issue::Issue;
use std::collections::{BTreeMap, BTreeSet};

/// Longest chain accepted (brand → sub-brand → … → design).
pub const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    /// The effective DNA: the leaf's id, name and scope, without `extends`.
    pub dna: Dna,
    /// Ids from the leaf up to the root.
    pub chain: Vec<String>,
    /// Collaborating brands that came in, in order.
    pub partners: Vec<String>,
    /// Findings about the chain and the merge (not the DNA validation itself).
    pub issues: Vec<Issue>,
}

/// Resolves `id` against `library`. It fails only when the leaf is missing; a broken parent stops the chain
/// there, keeps what was merged so far and is reported in `issues`.
pub fn resolve(id: &str, library: &[Dna]) -> Result<Resolved, Issue> {
    let mut by_id: BTreeMap<&str, &Dna> = BTreeMap::new();
    let mut issues = Vec::new();
    for (i, d) in library.iter().enumerate() {
        if by_id.insert(d.id.as_str(), d).is_some() {
            issues.push(Issue::error(
                "dna_duplicate",
                format!("/library/{i}"),
                format!("dos ADN se llaman {}", d.id),
            ));
        }
    }
    let leaf = *by_id.get(id).ok_or_else(|| {
        Issue::error(
            "dna_unknown",
            "/dna",
            format!("no hay ADN {id} en la biblioteca"),
        )
    })?;
    let (mut merged, chain) = resolve_line(leaf, &by_id, &mut issues);

    // Partners named anywhere along the chain, root first.
    let mut partners: Vec<String> = Vec::new();
    for layer in chain.iter().rev() {
        for p in &by_id[layer.as_str()].with {
            if !partners.contains(p) {
                partners.push(p.clone());
            }
        }
    }
    let mut joined = Vec::new();
    for pid in partners {
        let at = format!("/dna/{}/with/{pid}", leaf.id);
        let Some(partner) = by_id.get(pid.as_str()).copied() else {
            issues.push(Issue::error(
                "partner_unknown",
                at,
                format!("no hay ADN {pid}"),
            ));
            continue;
        };
        if chain.contains(&pid) {
            issues.push(Issue::error(
                "partner_in_chain",
                at,
                format!("{pid} ya está en la cadena: se extiende, no se colabora con él"),
            ));
            continue;
        }
        if partner.scope == Scope::Design {
            issues.push(Issue::error(
                "partner_scope",
                at,
                format!("{pid} es un diseño; un socio es una marca o una colección"),
            ));
            continue;
        }
        let mut partner_issues = Vec::new();
        let (resolved, _) = resolve_line(partner, &by_id, &mut partner_issues);
        issues.extend(partner_issues);
        bring_partner(&mut merged, &pid, &resolved);
        joined.push(pid);
    }

    merged.id = leaf.id.clone();
    merged.name = leaf.name.clone();
    merged.scope = leaf.scope;
    merged.format = leaf.format.clone();
    merged.extends = None;
    merged.with.clone_from(&joined);
    Ok(Resolved {
        dna: merged,
        chain,
        partners: joined,
        issues,
    })
}

/// Walks from `leaf` up through `extends` and merges from the root down. Returns the merged DNA and the chain
/// from the leaf up.
fn resolve_line(
    leaf: &Dna,
    by_id: &BTreeMap<&str, &Dna>,
    issues: &mut Vec<Issue>,
) -> (Dna, Vec<String>) {
    let mut chain = vec![leaf];
    let mut seen = BTreeSet::from([leaf.id.as_str()]);
    let mut current = leaf;
    while let Some(parent_id) = &current.extends {
        let at = format!("/dna/{}/extends", current.id);
        let Some(parent) = by_id.get(parent_id.as_str()).copied() else {
            issues.push(Issue::error(
                "extends_unknown",
                at,
                format!("no hay ADN {parent_id}"),
            ));
            break;
        };
        if !seen.insert(parent.id.as_str()) {
            issues.push(Issue::error(
                "extends_cycle",
                at,
                format!("{parent_id} ya está en la cadena"),
            ));
            break;
        }
        if chain.len() == MAX_DEPTH {
            issues.push(Issue::error(
                "extends_too_deep",
                at,
                format!("más de {MAX_DEPTH} capas"),
            ));
            break;
        }
        if parent.scope > current.scope {
            issues.push(Issue::error(
                "scope_order",
                at,
                format!(
                    "una capa {:?} no puede extender una {:?} ({parent_id})",
                    current.scope, parent.scope
                ),
            ));
            break;
        }
        chain.push(parent);
        current = parent;
    }

    let mut layers = chain.iter().rev();
    let root = layers.next().copied().unwrap_or(leaf);
    let mut merged = root.clone();
    let mut owner_scope: BTreeMap<String, Scope> = BTreeMap::new();
    record_owners(&mut owner_scope, root);
    for layer in layers {
        merge_layer(&mut merged, &mut owner_scope, layer, issues);
    }
    (merged, chain.iter().map(|d| d.id.clone()).collect())
}

/// Adds a resolved partner under its id: `pid/token` for colors, type and logos, `pid/rule` for rules.
fn bring_partner(merged: &mut Dna, pid: &str, partner: &Dna) {
    let ns = |id: &str| format!("{pid}/{id}");
    for (id, token) in &partner.colors {
        merged.colors.insert(ns(id), token.clone());
    }
    for (id, token) in &partner.typography {
        merged.typography.insert(ns(id), token.clone());
    }
    for (id, logo) in &partner.logos {
        let mut logo = logo.clone();
        logo.colors = logo.colors.iter().map(|c| ns(c)).collect();
        logo.by_technique = logo
            .by_technique
            .iter()
            .map(|(t, l)| (t.clone(), ns(l)))
            .collect();
        merged.logos.insert(ns(id), logo);
    }
    for (mode, map) in &partner.modes {
        let target = merged.modes.entry(mode.clone()).or_default();
        for (from, to) in map {
            target.insert(ns(from), ns(to));
        }
    }
    for rule in &partner.rules {
        let mut rule = rule.clone();
        rule.id = ns(&rule.id);
        match &mut rule.check {
            RuleCheck::MinContrast {
                foreground,
                background,
                ..
            } => {
                *foreground = ns(foreground);
                *background = ns(background);
            }
            RuleCheck::ForbiddenPair { a, b } => {
                *a = ns(a);
                *b = ns(b);
            }
            RuleCheck::SubstrateContrast { .. } | RuleCheck::MaxColors { .. } => {}
        }
        merged.rules.push(rule);
    }
}

fn key(kind: &str, id: &str) -> String {
    format!("{kind}/{id}")
}

fn record_owners(owners: &mut BTreeMap<String, Scope>, d: &Dna) {
    for id in d.colors.keys() {
        owners.insert(key("colors", id), d.scope);
    }
    for id in d.typography.keys() {
        owners.insert(key("typography", id), d.scope);
    }
    for id in d.logos.keys() {
        owners.insert(key("logos", id), d.scope);
    }
    for r in &d.rules {
        owners.insert(key("rules", &r.id), d.scope);
    }
}

fn merge_layer(
    merged: &mut Dna,
    owners: &mut BTreeMap<String, Scope>,
    layer: &Dna,
    out: &mut Vec<Issue>,
) {
    let mut note_override = |kind: &str, id: &str, owners: &BTreeMap<String, Scope>| {
        if let Some(scope) = owners.get(&key(kind, id))
            && *scope < layer.scope
        {
            out.push(Issue::warning(
                "token_overridden",
                format!("/dna/{}/{kind}/{id}", layer.id),
                format!(
                    "{} reemplaza {kind} {id}, heredado de la capa {scope:?}",
                    layer.id
                ),
            ));
        }
    };
    for (id, token) in &layer.colors {
        note_override("colors", id, owners);
        merged.colors.insert(id.clone(), token.clone());
    }
    for (id, token) in &layer.typography {
        note_override("typography", id, owners);
        merged.typography.insert(id.clone(), token.clone());
    }
    for (id, logo) in &layer.logos {
        note_override("logos", id, owners);
        merged.logos.insert(id.clone(), logo.clone());
    }
    for (mode, map) in &layer.modes {
        merged
            .modes
            .entry(mode.clone())
            .or_default()
            .extend(map.clone());
    }
    for rule in &layer.rules {
        match merged.rules.iter().position(|r| r.id == rule.id) {
            None => merged.rules.push(rule.clone()),
            Some(i) => {
                let owner = owners
                    .get(&key("rules", &rule.id))
                    .copied()
                    .unwrap_or(Scope::Brand);
                if owner < layer.scope {
                    out.push(Issue::error(
                        "rule_override_denied",
                        format!("/dna/{}/rules/{}", layer.id, rule.id),
                        format!(
                            "la regla {} viene de la capa {owner:?}; una capa de abajo no la reemplaza",
                            rule.id
                        ),
                    ));
                    continue;
                }
                merged.rules[i] = rule.clone();
            }
        }
    }
    // The layer now owns whatever it defined (a rule it was denied stays with its owner).
    for id in layer.colors.keys() {
        owners.insert(key("colors", id), layer.scope);
    }
    for id in layer.typography.keys() {
        owners.insert(key("typography", id), layer.scope);
    }
    for id in layer.logos.keys() {
        owners.insert(key("logos", id), layer.scope);
    }
    for r in &layer.rules {
        owners.entry(key("rules", &r.id)).or_insert(layer.scope);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dna(v: serde_json::Value) -> Dna {
        serde_json::from_value(v).unwrap()
    }

    fn library() -> Vec<Dna> {
        vec![
            dna(
                json!({"format": "nu9ve-brand/1", "id": "acme", "name": "Acme", "scope": "brand",
                "colors": {"ink": {"value": "#111111"}, "paper": {"value": "#FFFFFF"}},
                "rules": [{"id": "few", "kind": "max_colors", "max": 4}]}),
            ),
            dna(
                json!({"format": "nu9ve-brand/1", "id": "summer", "name": "Verano", "scope": "collection",
                "extends": "acme",
                "colors": {"sun": {"value": "#FFB000"}, "ink": {"value": "#222222"}},
                "rules": [{"id": "few", "kind": "max_colors", "max": 9}, {"id": "readable", "kind": "substrate_contrast", "ratio": 3}]}),
            ),
            dna(
                json!({"format": "nu9ve-brand/1", "id": "post-42", "name": "Post 42", "scope": "design",
                "extends": "summer", "colors": {"pop": {"value": "#FF0066"}}}),
            ),
        ]
    }

    #[test]
    fn a_design_inherits_the_collection_and_the_brand() {
        let r = resolve("post-42", &library()).unwrap();
        assert_eq!(r.chain, ["post-42", "summer", "acme"]);
        let d = &r.dna;
        assert_eq!(
            (d.id.as_str(), d.scope, d.extends.as_ref()),
            ("post-42", Scope::Design, None)
        );
        for c in ["ink", "paper", "sun", "pop"] {
            assert!(d.colors.contains_key(c), "{c}");
        }
        assert_eq!(
            d.colors["ink"].value, "#222222",
            "the collection replaced ink"
        );
        assert_eq!(d.rules.len(), 2);
        let few = d.rules.iter().find(|r| r.id == "few").unwrap();
        assert_eq!(
            few.check,
            crate::dna::RuleCheck::MaxColors { max: 4 },
            "the brand rule stays"
        );
        let codes: Vec<_> = r.issues.iter().map(|i| i.code).collect();
        assert_eq!(codes, ["token_overridden", "rule_override_denied"]);
        assert!(d.validate().is_empty(), "{:?}", d.validate());
    }

    #[test]
    fn broken_chains_are_reported() {
        let mut lib = library();
        lib.push(dna(json!({"format": "nu9ve-brand/1", "id": "orphan", "name": "x", "scope": "design", "extends": "nope"})));
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "a", "name": "a", "extends": "b"}),
        ));
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "b", "name": "b", "extends": "a"}),
        ));
        lib.push(dna(json!({"format": "nu9ve-brand/1", "id": "upside", "name": "u", "scope": "brand", "extends": "post-42"})));
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "acme", "name": "again"}),
        ));
        let code = |id: &str| {
            resolve(id, &lib)
                .unwrap()
                .issues
                .iter()
                .map(|i| i.code)
                .collect::<Vec<_>>()
        };
        assert!(code("orphan").contains(&"extends_unknown"));
        assert!(code("a").contains(&"extends_cycle"));
        assert!(code("upside").contains(&"scope_order"));
        assert!(code("orphan").contains(&"dna_duplicate"));
        assert_eq!(resolve("missing", &lib).unwrap_err().code, "dna_unknown");
    }

    #[test]
    fn a_sub_brand_replaces_silently() {
        let lib = vec![
            dna(
                json!({"format": "nu9ve-brand/1", "id": "acme", "name": "Acme", "colors": {"ink": {"value": "#111111"}},
                "rules": [{"id": "few", "kind": "max_colors", "max": 4}]}),
            ),
            dna(
                json!({"format": "nu9ve-brand/1", "id": "acme-kids", "name": "Acme Kids", "extends": "acme",
                "colors": {"ink": {"value": "#3355FF"}}, "rules": [{"id": "few", "kind": "max_colors", "max": 6}]}),
            ),
        ];
        let r = resolve("acme-kids", &lib).unwrap();
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        assert_eq!(r.dna.colors["ink"].value, "#3355FF");
        assert_eq!(
            r.dna.rules[0].check,
            crate::dna::RuleCheck::MaxColors { max: 6 }
        );
    }

    #[test]
    fn a_collab_brings_the_partner_under_its_name() {
        let mut lib = library();
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "zeta", "name": "Zeta", "scope": "brand",
            "colors": {"ink": {"value": "#004422"}, "cream": {"value": "#FFF4DD"}},
            "logos": {"z": {"asset": "z.svg", "kind": "mark", "min_size_mm": 20, "colors": ["ink"]}},
            "rules": [{"id": "dark", "kind": "min_contrast", "foreground": "ink", "background": "cream", "ratio": 4.5}]}),
        ));
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "acme-x-zeta", "name": "Acme × Zeta", "scope": "collection",
            "extends": "acme", "with": ["zeta", "nobody", "acme"]}),
        ));
        let r = resolve("acme-x-zeta", &lib).unwrap();
        assert_eq!(r.chain, ["acme-x-zeta", "acme"]);
        assert_eq!(r.partners, ["zeta"]);
        let d = &r.dna;
        assert_eq!(
            d.colors["ink"].value, "#111111",
            "the own line keeps its ink"
        );
        assert_eq!(d.colors["zeta/ink"].value, "#004422");
        assert_eq!(d.logos["zeta/z"].colors, ["zeta/ink"]);
        let rule = d.rules.iter().find(|r| r.id == "zeta/dark").unwrap();
        assert_eq!(
            rule.check,
            RuleCheck::MinContrast {
                foreground: "zeta/ink".into(),
                background: "zeta/cream".into(),
                ratio: 4.5
            }
        );
        let codes: Vec<_> = r.issues.iter().map(|i| i.code).collect();
        assert_eq!(codes, ["partner_unknown", "partner_in_chain"]);
        assert!(d.validate().is_empty(), "{:?}", d.validate());

        // A design below the collab inherits the partner too.
        lib.push(dna(
            json!({"format": "nu9ve-brand/1", "id": "tee", "name": "Tee", "scope": "design", "extends": "acme-x-zeta"}),
        ));
        assert_eq!(resolve("tee", &lib).unwrap().partners, ["zeta"]);
    }
}
