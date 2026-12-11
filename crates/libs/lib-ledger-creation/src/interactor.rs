//! Create a Ledger, the module's one Interactor: it checks the base Unit by Add unit's rules,
//! builds what every new Ledger starts with around it and creates the file through the port once.
//! A refusal or a failure writes nothing and raises the Error Toast that says why (ADR-0048);
//! the Client opens the new Ledger and says it was created.

use std::path::{Path, PathBuf};

use lib_core::{Date, FinancialYearStart, LedgerName, Owner, UnitId};
use lib_locale::Currency;
use lib_toast::{Notice, Notify, ToastKind};
use lib_units::interactor::AddUnit;
use lib_units::{Precision, UnitKind, UnitRow, is_fixed_key};

use crate::error::{Error, Result};
use crate::msg;
use crate::protocols::LedgerCreation;
use crate::starting::NewLedger;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateLedger {
    /// Where the Ledger file goes; nothing may be there yet.
    pub path: PathBuf,
    /// The base Unit, as Add unit would add it. It is the Ledger's only Unit, so it is quoted in
    /// itself.
    pub base_unit: AddUnit,
    /// The Personal Institution's name, the Client's "Personal" Message (ADR-0049).
    pub personal: String,
    /// The Ledger name, Owner and Financial year start the Ledger is made with (ADR-0061): a
    /// Client passes [`name_for`] the path, no Owner and the Locale's month.
    pub name: LedgerName,
    pub owner: Option<Owner>,
    pub financial_year_start: FinancialYearStart,
}

/// What a create made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerCreated {
    pub path: PathBuf,
    pub base_unit: UnitId,
}

impl CreateLedger {
    /// Creates the Ledger file, or raises the Error Toast that says why it didn't through
    /// `notify`.
    ///
    /// # Errors
    /// `CodeNeeded`, `NameNeeded` or `Unit` for a base Unit Add unit would refuse, and `Failed`
    /// when the port wrote no file.
    pub fn run(
        self,
        creation: &mut dyn LedgerCreation,
        notify: &mut dyn Notify,
    ) -> Result<LedgerCreated> {
        let path = self.path.clone();
        let base_unit = self.base_unit.id;
        let kind = self.base_unit.kind;
        let outcome = self.apply(creation);
        match &outcome {
            Ok(_) => tracing::info!(
                path = %path.display(),
                unit_id = %base_unit,
                ?kind,
                "Created a Ledger"
            ),
            Err(refusal) => {
                tracing::info!(path = %path.display(), %refusal, "Refused to create a Ledger");
                notify.notify(Notice::Toast(
                    ToastKind::Error,
                    lib_locale::msg::toast_ledger_create_failed(
                        &file_name(&path),
                        &reason(*refusal),
                    ),
                ));
            }
        }
        outcome
    }

    fn apply(self, creation: &mut dyn LedgerCreation) -> Result<LedgerCreated> {
        let unit = checked(self.base_unit)?;
        let base_unit = unit.id;
        let ledger = NewLedger::new(
            unit,
            &self.personal,
            self.name,
            self.owner,
            self.financial_year_start,
        );
        creation.create_ledger(&self.path, &ledger)?;
        Ok(LedgerCreated {
            path: self.path,
            base_unit,
        })
    }
}

/// The base Unit a new Ledger is prefilled with: `currency`, the Locale's (`Locale::currency`), with
/// no Price Source and quoted in itself, named in the Locale in effect.
pub fn base_unit_for(currency: Currency, created_on: Date) -> AddUnit {
    let id = UnitId::new();
    AddUnit {
        id,
        code: currency.code().to_string(),
        name: currency.name(),
        kind: UnitKind::Currency,
        precision: Precision::of_kind(UnitKind::Currency),
        quote: id,
        link: None,
        created_on,
    }
}

/// The name a Ledger made at `path` starts with: its file name without `.pldb`, cut to the most a
/// name holds, or the Locale's fallback Message when that is blank (#1348).
#[expect(
    clippy::expect_used,
    reason = "the fallback is a Catalogue Message, which is never blank"
)]
pub fn name_for(path: &Path) -> LedgerName {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    LedgerName::from_file_stem(&stem, &lib_locale::msg::ledger_name_fallback())
        .expect("the fallback ledger name Message is never blank")
}

/// The base Unit Add unit would add, as the Ledger's only Unit: no other Unit or stored Price
/// Source exists yet, so it is quoted in itself and priced by hand or by a built-in.
fn checked(draft: AddUnit) -> Result<UnitRow> {
    let code = draft.code.trim();
    let name = draft.name.trim();
    if code.is_empty() {
        return Err(Error::CodeNeeded);
    }
    if name.is_empty() {
        return Err(Error::NameNeeded);
    }
    if draft
        .link
        .as_ref()
        .is_some_and(|link| !is_fixed_key(&link.source))
    {
        return Err(lib_units::Error::PriceSourceGone.into());
    }
    if draft.quote != draft.id {
        return Err(lib_units::Error::QuoteGone.into());
    }
    Ok(UnitRow {
        id: draft.id,
        created_on: Some(draft.created_on),
        ..UnitRow::new(
            code.to_string(),
            name.to_string(),
            draft.kind,
            draft.precision,
            draft.quote,
            draft.link,
        )
    })
}

/// The Toast's reason for `refusal`.
fn reason(refusal: Error) -> String {
    match refusal {
        Error::CodeNeeded => msg::ledger_creation_code_needed(),
        Error::NameNeeded => msg::ledger_creation_name_needed(),
        Error::Unit(lib_units::Error::PriceSourceGone) => msg::ledger_creation_price_source_gone(),
        Error::Unit(lib_units::Error::QuoteGone) => msg::ledger_creation_quote_gone(),
        Error::Unit(other) => {
            debug_assert!(false, "creating a Ledger never refuses with {other:?}");
            msg::ledger_creation_base_unit_invalid()
        }
        Error::Exists => msg::ledger_creation_exists(),
        Error::Unwritable => msg::ledger_creation_unwritable(),
    }
}

/// The name a Toast gives the file at `path`.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::fake::InMemoryLedgerCreation;
    use lib_units::PriceLink;

    fn path() -> PathBuf {
        PathBuf::from("/ledgers/teda.pldb")
    }

    /// The base Unit en-AU prefills.
    fn aud() -> AddUnit {
        let id = UnitId::new();
        AddUnit {
            id,
            code: "AUD".into(),
            name: "Australian Dollar".into(),
            kind: UnitKind::Currency,
            precision: Precision::of_kind(UnitKind::Currency),
            quote: id,
            link: None,
            created_on: Date::ymd(2026, 9, 19),
        }
    }

    fn create(
        port: &mut InMemoryLedgerCreation,
        base_unit: AddUnit,
    ) -> (Result<LedgerCreated>, Vec<Notice>) {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        let mut notices = Vec::new();
        let outcome = CreateLedger {
            path: path(),
            base_unit,
            personal: "Personal".into(),
            name: name_for(&path()),
            owner: None,
            financial_year_start: FinancialYearStart::JULY,
        }
        .run(port, &mut notices);
        (outcome, notices)
    }

    /// Runs a create that should be refused, checks it wrote nothing and returns the refusal and
    /// the Toast's text.
    fn refused(base_unit: AddUnit) -> (Error, String) {
        let mut port = InMemoryLedgerCreation::default();
        let (outcome, notices) = create(&mut port, base_unit);
        assert_eq!(port.calls, 0, "a refused base Unit never reaches the port");
        let refusal = outcome.expect_err("the base Unit should be refused");
        let [Notice::Toast(ToastKind::Error, text)] = notices.as_slice() else {
            panic!("one Error Toast, not {notices:?}");
        };
        (refusal, text.clone())
    }

    #[test]
    fn a_new_ledger_starts_with_the_personal_institution_the_base_unit_personal_spending_and_the_default_types()
     {
        let mut port = InMemoryLedgerCreation::default();
        let base = aud();

        let (outcome, notices) = create(&mut port, base.clone());

        let created = outcome.expect("a free path and a valid base Unit");
        assert_eq!(created.base_unit, base.id);
        assert!(notices.is_empty(), "the Client says it was created");
        assert_eq!(port.calls, 1, "the port is called once");
        let ledger = &port.ledgers[&path()];
        assert_eq!(ledger.personal.id, lib_core::InstitutionId::SEED_PERSONAL);
        assert_eq!(ledger.personal.name, "Personal");
        assert_eq!(ledger.personal.usual_unit, None, "no Usual unit");
        assert_eq!(
            (ledger.base_unit.id, ledger.base_unit.code.as_str()),
            (base.id, "AUD")
        );
        assert!(ledger.base_unit.is_active && ledger.base_unit.prices.is_empty());
        assert_eq!(ledger.budget.unit, base.id);
        assert!(ledger.budget.is_default);
        assert!(ledger.budget.account_ids.is_empty(), "on no Accounts");
        assert!(ledger.budget.limits.is_empty(), "with no amounts");
        assert_eq!(ledger.document_types, lib_documents::types::default_types());
        assert_eq!(ledger.name.as_str(), "teda");
        assert_eq!(ledger.owner, None);
        assert_eq!(ledger.financial_year_start, FinancialYearStart::JULY);
    }

    #[test]
    fn a_new_ledger_is_named_for_its_file_cut_to_sixty_characters_or_the_fallback() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        assert_eq!(
            name_for(Path::new("/ledgers/household.pldb")).as_str(),
            "household"
        );
        let long = format!("/ledgers/{}.pldb", "a".repeat(75));
        assert_eq!(name_for(Path::new(&long)).as_str(), "a".repeat(60));
        assert_eq!(
            name_for(Path::new("/ledgers/  .pldb")).as_str(),
            "My ledger"
        );
    }

    #[test]
    fn the_base_units_code_and_name_are_trimmed() {
        let mut port = InMemoryLedgerCreation::default();

        let (outcome, _) = create(
            &mut port,
            AddUnit {
                code: " AUD ".into(),
                name: "Australian Dollar\t".into(),
                ..aud()
            },
        );

        outcome.expect("a valid base Unit");
        let unit = &port.ledgers[&path()].base_unit;
        assert_eq!(
            (unit.code.as_str(), unit.name.as_str()),
            ("AUD", "Australian Dollar")
        );
    }

    #[test]
    fn a_base_unit_on_a_built_in_source_is_taken() {
        let mut port = InMemoryLedgerCreation::default();
        let base = aud();
        let id = base.id;

        let (outcome, _) = create(
            &mut port,
            AddUnit {
                kind: UnitKind::Crypto,
                quote: id,
                link: Some(PriceLink {
                    source: "coingecko".into(),
                    symbol: "bitcoin".into(),
                }),
                ..base
            },
        );

        assert!(outcome.is_ok(), "{outcome:?}");
    }

    #[test]
    fn a_base_unit_with_no_code_is_refused() {
        let (refusal, text) = refused(AddUnit {
            code: "  ".into(),
            ..aud()
        });

        assert_eq!(refusal, Error::CodeNeeded);
        assert_eq!(
            text,
            "Couldn't create ledger teda.pldb: its base unit needs a code"
        );
    }

    #[test]
    fn a_base_unit_with_no_name_is_refused() {
        let (refusal, _) = refused(AddUnit {
            name: String::new(),
            ..aud()
        });

        assert_eq!(refusal, Error::NameNeeded);
    }

    #[test]
    fn a_base_unit_quoted_in_another_unit_is_refused() {
        let (refusal, _) = refused(AddUnit {
            quote: UnitId::new(),
            link: None,
            ..aud()
        });

        assert_eq!(refusal, Error::Unit(lib_units::Error::QuoteGone));
    }

    #[test]
    fn a_base_unit_on_a_custom_source_is_refused_as_none_exists_yet() {
        let base = aud();
        let id = base.id;
        let (refusal, _) = refused(AddUnit {
            quote: id,
            link: Some(PriceLink {
                source: "Broker".into(),
                symbol: "x".into(),
            }),
            ..base
        });

        assert_eq!(refusal, Error::Unit(lib_units::Error::PriceSourceGone));
    }

    #[test]
    fn a_path_already_taken_raises_an_error_toast_and_writes_nothing() {
        let mut port = InMemoryLedgerCreation::default();
        port.occupied.insert(path());

        let (outcome, notices) = create(&mut port, aud());

        assert_eq!(outcome, Err(Error::Exists));
        assert!(port.ledgers.is_empty());
        assert_eq!(
            notices,
            [Notice::Toast(
                ToastKind::Error,
                "Couldn't create ledger teda.pldb: a file of that name is already there".into()
            )]
        );
    }

    #[test]
    fn a_failed_write_raises_an_error_toast() {
        let mut port = InMemoryLedgerCreation {
            broken: true,
            ..InMemoryLedgerCreation::default()
        };

        let (outcome, notices) = create(&mut port, aud());

        assert_eq!(outcome, Err(Error::Unwritable));
        assert_eq!(port.calls, 1);
        assert_eq!(
            notices,
            [Notice::Toast(
                ToastKind::Error,
                "Couldn't create ledger teda.pldb: it can't be written there".into()
            )]
        );
    }

    #[test]
    fn each_locales_prefill_is_its_currency_with_no_source_and_creates_a_ledger() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        for (locale, code, name) in [
            (lib_locale::Locale::EnUs, "USD", "US Dollar"),
            (lib_locale::Locale::EnGb, "GBP", "British Pound"),
            (lib_locale::Locale::EnAu, "AUD", "Australian Dollar"),
            (lib_locale::Locale::EnXa, "USD", "US Dollar"),
        ] {
            let base = base_unit_for(locale.currency(), Date::ymd(2026, 9, 19));
            assert_eq!(
                (base.code.as_str(), base.name.as_str(), base.kind),
                (code, name, UnitKind::Currency),
                "{locale}"
            );
            assert_eq!((base.quote, &base.link), (base.id, &None));
            let mut port = InMemoryLedgerCreation::default();
            assert!(create(&mut port, base).0.is_ok(), "{locale}");
        }
    }
}
