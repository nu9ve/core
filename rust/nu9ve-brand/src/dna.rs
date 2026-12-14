//! Brand DNA (`nu9ve-brand/1`, contracts/nu9ve-brand-v1.md): colors with roles, modes, typography, logos and
//! rules, defined once and resolved by every design, placement and output.

use crate::color::{Srgb, contrast_ratio};
use crate::issue::{Issue, Severity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: &str = "nu9ve-brand/1";

/// Color roles the app knows. Others are allowed and only warned about, so a brand can grow its own.
pub const COLOR_ROLES: &[&str] = &[
    "primary",
    "secondary",
    "accent",
    "background",
    "surface",
    "ink",
    "muted",
    "success",
    "warning",
    "danger",
];

pub const TYPE_ROLES: &[&str] = &["display", "text", "mono"];

/// Where a DNA sits. A lower scope inherits from a higher one: brand → collection → design (a post, a drop,
/// one piece). A brand may also extend a brand (sub-brand); brands that work together use `with`. See contracts/nu9ve-brand-v1.md §1.1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Brand,
    Collection,
    Design,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dna {
    pub format: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub scope: Scope,
    /// Id of the DNA this one inherits from; resolved by [`crate::layers::resolve`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// Brands this one collaborates with (a collab, a co-branded drop). Their tokens come in as `partner/id`,
    /// their rules apply and cannot be relaxed. See [`crate::layers::resolve`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
    #[serde(default)]
    pub colors: BTreeMap<String, ColorToken>,
    /// Mode → color id → color id it becomes in that mode (`"dark-garment": {"ink": "paper"}`).
    #[serde(default)]
    pub modes: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub typography: BTreeMap<String, TypeToken>,
    #[serde(default)]
    pub logos: BTreeMap<String, Logo>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorToken {
    /// `#RRGGBB` in sRGB.
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The person's own spot reference (a supplier code). The suite ships no licensed spot library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<String>,
    /// Approved CMYK build, 0–100 each, when the brand has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmyk: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeToken {
    pub family: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoKind {
    Primary,
    Mark,
    Wordmark,
    Mono,
    Inverted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Logo {
    /// Path inside the package or `sha256-<hex>.<ext>` asset name.
    pub asset: String,
    pub kind: LogoKind,
    /// Smallest printed width, in millimetres.
    pub min_size_mm: f64,
    /// Smallest width on a screen, in pixels. Without it, screen formats do not check the logo size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size_px: Option<f64>,
    /// Clear space around the logo as a fraction of its width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_space: Option<f64>,
    /// Color ids the logo uses.
    #[serde(default)]
    pub colors: Vec<String>,
    /// Technique id → logo id to use instead (the embroidery or one-ink version).
    #[serde(default)]
    pub by_technique: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    #[serde(default = "default_severity")]
    pub severity: RuleSeverity,
    #[serde(flatten)]
    pub check: RuleCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSeverity {
    Warning,
    Error,
}

impl From<RuleSeverity> for Severity {
    fn from(s: RuleSeverity) -> Self {
        match s {
            RuleSeverity::Warning => Severity::Warning,
            RuleSeverity::Error => Severity::Error,
        }
    }
}

fn default_severity() -> RuleSeverity {
    RuleSeverity::Error
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleCheck {
    /// Two DNA colors that will be placed one on the other must reach this WCAG 2 ratio.
    MinContrast {
        foreground: String,
        background: String,
        ratio: f64,
    },
    /// Every color of a design must reach this ratio against the substrate (garment, mug, paper).
    SubstrateContrast { ratio: f64 },
    /// Color `a` is never placed on color `b` (or on a substrate of that color).
    ForbiddenPair { a: String, b: String },
    /// A design of this brand uses at most this many distinct colors.
    MaxColors { max: u32 },
}

impl Dna {
    pub fn from_json(text: &str) -> Result<Self, nu9ve_json::Error> {
        serde_json::from_str(text).map_err(|e| nu9ve_json::Error::new("invalid_dna", e.to_string()))
    }

    /// Resolves `#RRGGBB` or a color id, through a mode when one is given.
    pub fn resolve_color(&self, reference: &str, mode: Option<&str>) -> Option<Srgb> {
        if reference.starts_with('#') {
            return Srgb::parse_hex(reference);
        }
        let id = mode
            .and_then(|m| self.modes.get(m))
            .and_then(|map| map.get(reference))
            .map_or(reference, String::as_str);
        self.colors.get(id).and_then(|t| Srgb::parse_hex(&t.value))
    }

    /// Findings about the DNA itself, before any design uses it.
    pub fn validate(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        if self.format != FORMAT {
            out.push(Issue::error(
                "format_unknown",
                "/format",
                format!("se esperaba {FORMAT} y llegó {}", self.format),
            ));
        }
        if self.id.trim().is_empty() {
            out.push(Issue::error("id_missing", "/id", "el ADN necesita un id"));
        }
        self.validate_ids(&mut out);
        self.validate_colors(&mut out);
        self.validate_modes(&mut out);
        self.validate_typography(&mut out);
        self.validate_logos(&mut out);
        self.validate_rules(&mut out);
        out
    }

    /// `partner/id` is reserved for the tokens a collaboration brings in.
    fn validate_ids(&self, out: &mut Vec<Issue>) {
        let ids = self
            .colors
            .keys()
            .map(|id| ("colors", id))
            .chain(self.typography.keys().map(|id| ("typography", id)))
            .chain(self.logos.keys().map(|id| ("logos", id)))
            .chain(self.rules.iter().map(|r| ("rules", &r.id)));
        for (kind, id) in ids {
            let partner = id.split_once('/').map(|(p, _)| p);
            let ok =
                !id.trim().is_empty() && partner.is_none_or(|p| self.with.iter().any(|w| w == p));
            if !ok {
                out.push(Issue::error(
                    "token_id_invalid",
                    format!("/{kind}/{id}"),
                    format!("{id}: un id no va vacío y sólo lleva `/` en los tokens de un socio"),
                ));
            }
        }
    }

    fn validate_colors(&self, out: &mut Vec<Issue>) {
        for (id, token) in &self.colors {
            let at = format!("/colors/{id}");
            if Srgb::parse_hex(&token.value).is_none() {
                out.push(Issue::error(
                    "color_invalid",
                    &at,
                    format!("{} no es #RRGGBB", token.value),
                ));
            }
            if let Some(role) = &token.role
                && !COLOR_ROLES.contains(&role.as_str())
            {
                out.push(Issue::warning(
                    "role_unknown",
                    &at,
                    format!("no hay rol de color {role}"),
                ));
            }
            if let Some(cmyk) = token.cmyk
                && cmyk.iter().any(|v| !(0.0..=100.0).contains(v))
            {
                out.push(Issue::error(
                    "cmyk_invalid",
                    &at,
                    "los valores CMYK van de 0 a 100",
                ));
            }
        }
    }

    fn validate_modes(&self, out: &mut Vec<Issue>) {
        for (mode, map) in &self.modes {
            for (from, to) in map {
                for id in [from, to] {
                    if !self.colors.contains_key(id) {
                        out.push(Issue::error(
                            "token_unknown",
                            format!("/modes/{mode}/{from}"),
                            format!("no hay color {id}"),
                        ));
                    }
                }
            }
        }
    }

    fn validate_typography(&self, out: &mut Vec<Issue>) {
        for (id, token) in &self.typography {
            let at = format!("/typography/{id}");
            if token.family.trim().is_empty() {
                out.push(Issue::error(
                    "font_family_missing",
                    &at,
                    "un token de tipografía necesita una familia",
                ));
            }
            if let Some(role) = &token.role
                && !TYPE_ROLES.contains(&role.as_str())
            {
                out.push(Issue::warning(
                    "role_unknown",
                    &at,
                    format!("no hay rol de tipografía {role}"),
                ));
            }
        }
    }

    fn validate_logos(&self, out: &mut Vec<Issue>) {
        for (id, logo) in &self.logos {
            let at = format!("/logos/{id}");
            if logo.min_size_mm <= 0.0 || !logo.min_size_mm.is_finite() {
                out.push(Issue::error(
                    "logo_min_size_invalid",
                    &at,
                    "min_size_mm tiene que ser positivo",
                ));
            }
            if logo.min_size_px.is_some_and(|v| v <= 0.0 || !v.is_finite()) {
                out.push(Issue::error(
                    "logo_min_size_invalid",
                    &at,
                    "min_size_px tiene que ser positivo",
                ));
            }
            for color in &logo.colors {
                if !self.colors.contains_key(color) {
                    out.push(Issue::error(
                        "token_unknown",
                        &at,
                        format!("no hay color {color}"),
                    ));
                }
            }
            for (technique, variant) in &logo.by_technique {
                if !self.logos.contains_key(variant) {
                    out.push(Issue::error(
                        "token_unknown",
                        format!("{at}/by_technique/{technique}"),
                        format!("no hay logo {variant}"),
                    ));
                }
            }
        }
    }

    fn validate_rules(&self, out: &mut Vec<Issue>) {
        let mut seen = BTreeSet::new();
        for (i, rule) in self.rules.iter().enumerate() {
            let at = format!("/rules/{i}");
            if !seen.insert(rule.id.as_str()) {
                out.push(Issue::error(
                    "rule_duplicate",
                    &at,
                    format!("la regla {} aparece dos veces", rule.id),
                ));
            }
            match &rule.check {
                RuleCheck::MinContrast {
                    foreground,
                    background,
                    ratio,
                } => {
                    let fg = self.known_color(foreground, &at, out);
                    let bg = self.known_color(background, &at, out);
                    if let (Some(fg), Some(bg)) = (fg, bg) {
                        let got = contrast_ratio(fg, bg);
                        if got < *ratio {
                            out.push(Issue::new(
                                "rule_min_contrast",
                                rule.severity.into(),
                                &at,
                                format!("{foreground} on {background} is {got:.2}:1, rule {} asks {ratio}:1", rule.id),
                            ));
                        }
                    }
                }
                RuleCheck::ForbiddenPair { a, b } => {
                    self.known_color(a, &at, out);
                    self.known_color(b, &at, out);
                }
                RuleCheck::SubstrateContrast { ratio } if !(1.0..=21.0).contains(ratio) => {
                    out.push(Issue::error(
                        "rule_invalid",
                        &at,
                        "un contraste va de 1 a 21",
                    ));
                }
                RuleCheck::MaxColors { max: 0 } => {
                    out.push(Issue::error(
                        "rule_invalid",
                        &at,
                        "max_colors tiene que ser al menos 1",
                    ));
                }
                RuleCheck::SubstrateContrast { .. } | RuleCheck::MaxColors { .. } => {}
            }
        }
    }

    fn known_color(&self, id: &str, at: &str, out: &mut Vec<Issue>) -> Option<Srgb> {
        let color = self.resolve_color(id, None);
        if color.is_none() {
            out.push(Issue::error(
                "token_unknown",
                at,
                format!("no hay color {id}"),
            ));
        }
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dna(json: serde_json::Value) -> Dna {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn resolves_literals_tokens_and_modes() {
        let d = dna(serde_json::json!({
            "format": FORMAT, "id": "x", "name": "X",
            "colors": {"ink": {"value": "#111111"}, "paper": {"value": "#F4F1EA"}},
            "modes": {"dark-garment": {"ink": "paper"}}
        }));
        assert_eq!(d.resolve_color("ink", None), Srgb::parse_hex("#111111"));
        assert_eq!(
            d.resolve_color("ink", Some("dark-garment")),
            Srgb::parse_hex("#F4F1EA")
        );
        assert_eq!(d.resolve_color("#00FF00", None), Some(Srgb::new(0, 255, 0)));
        assert_eq!(d.resolve_color("nope", None), None);
        assert!(d.validate().is_empty(), "{:?}", d.validate());
    }

    #[test]
    fn reports_broken_references_and_failing_rules() {
        let d = dna(serde_json::json!({
            "format": "nu9ve-brand/9", "id": "", "name": "X",
            "colors": {"a": {"value": "#777777", "role": "weird"}, "b": {"value": "#FFFFFF"}, "bad": {"value": "red"}},
            "logos": {"l": {"asset": "l.svg", "kind": "mark", "min_size_mm": 0, "colors": ["zz"], "by_technique": {"embroidery": "nope"}}},
            "rules": [
                {"id": "r", "kind": "min_contrast", "foreground": "a", "background": "b", "ratio": 4.5},
                {"id": "r", "kind": "max_colors", "max": 0, "severity": "warning"}
            ]
        }));
        let codes: Vec<_> = d.validate().iter().map(|i| i.code).collect();
        for code in [
            "format_unknown",
            "id_missing",
            "color_invalid",
            "role_unknown",
            "logo_min_size_invalid",
            "token_unknown",
            "rule_min_contrast",
            "rule_duplicate",
            "rule_invalid",
        ] {
            assert!(codes.contains(&code), "missing {code} in {codes:?}");
        }
    }
}
