//! Pure-Rust Finance, Accounting & Banking engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 financial, banking, payment, accounting, and reporting formats (`MediaKind::Finance`) with zero new dependencies:
//! - **OFX / QFX** (`.ofx`, `.qfx`): Open Financial Exchange SGML/XML bank & card statements (`STMTTRN`, `LEDGERBAL`)
//! - **QIF** (`.qif`): Quicken Interchange Format (`!Type:Bank`, `D`, `T`, `P`, `M`, `L`, `^`)
//! - **SWIFT MT940** (`.mt940`, `.sta`): Structured international bank statements (`:20:`, `:25:`, `:60F:`, `:61:`, `:86:`, `:62F:`)
//! - **ISO 20022 `camt.053`** (`.camt053`, `.camt`): Bank-to-Customer Statement XML (`<BkToCstmrStmt>`, `<Ntry>`, `<Bal>`)
//! - **ISO 20022 `pain.001`** (`.pain001`, `.sepa`): SEPA Customer Credit Transfer Initiation XML (`<CstmrCdtTrfInitn>`, `<CdtTrfTxInf>`)
//! - **NACHA / ACH** (`.ach`, `.nacha`): US fixed-width 94-column ACH payment batch files (Record Types `1`, `5`, `6`, `8`, `9`)
//! - **Beancount** (`.beancount`): Plain-text double-entry accounting ledger (`YYYY-MM-DD * "Payee" "Memo"`, postings)
//! - **Ledger / hledger** (`.ledger`, `.journal`): Plain-text double-entry journal (`YYYY-MM-DD * Payee`, indented postings)
//! - **XBRL / iXBRL** (`.xbrl`): Structured financial reporting filings (`<xbrl>`, `<context>`, `<unit>`, GAAP/IFRS facts)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Value as JsonValue, json};

use crate::bundle::BundleEntry;
use crate::diff::FinanceDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, FinanceInfo, FinanceTxnPreview};
use crate::recipe::Operation;

const MAX_FIN_TXNS: usize = 8_192;

#[derive(Debug, Clone, Default)]
pub(crate) struct FinanceTxn {
    pub(crate) date: String,
    pub(crate) amount: f64,
    pub(crate) currency: String,
    pub(crate) payee: String,
    pub(crate) memo: String,
    pub(crate) category: String,
    pub(crate) account: String,
    pub(crate) fitid: Option<String>,
    pub(crate) counterparty_iban: Option<String>,
    pub(crate) routing: Option<String>,
    pub(crate) unbalanced: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct FinanceDoc {
    pub(crate) fin_kind: String,
    pub(crate) title: String,
    pub(crate) currency: String,
    pub(crate) account_id: Option<String>,
    pub(crate) bank_id: Option<String>,
    pub(crate) opening_balance: Option<f64>,
    pub(crate) closing_balance: Option<f64>,
    pub(crate) txns: Vec<FinanceTxn>,
}

// ---------------------------------------------------------------------------
// Public Crate Entrypoints
// ---------------------------------------------------------------------------

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_finance(format, bytes)?;
    let info = build_finance_info(&doc);
    Ok(AssetInspection {
        format,
        kind: MediaKind::Finance,
        byte_size: bytes.len(),
        width: Some(960),
        height: Some(560),
        layers: Vec::new(),
        colors: Vec::new(),
        animation: None,
        scene3d: None,
        video: None,
        subtitle: None,
        photo: None,
        document: None,
        data: None,
        localization: None,
        geo: None,
        bio: None,
        cad: None,
        music: None,
        archive: None,
        web: None,
        log: None,
        security: None,
        network: None,
        devops: None,
        finance: Some(info),
        academic: None,
        ml: None,
        med: None,
        game: None,
        telemetry: None,
        export_targets: format.export_targets().to_vec(),
    })
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_finance(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::FinRedactPii => {
                let n = apply_redact_pii(&mut doc);
                applied.push(format!("fin-redact-pii ({n} PII fields masked)"));
            }
            Operation::FinReconcile => {
                let n = apply_reconcile(&mut doc);
                applied.push(format!("fin-reconcile ({n} balances/postings reconciled)"));
            }
            Operation::FinCategorize => {
                let n = apply_categorize(&mut doc);
                applied.push(format!("fin-categorize ({n} transactions categorized)"));
            }
            Operation::FinConvertCurrency {
                target_currency,
                rate,
            } => {
                let ccy = apply_convert_currency(&mut doc, target_currency, *rate);
                applied.push(format!("fin-convert-currency (-> {ccy} @ {rate:.4})"));
            }
            Operation::FinFilter {
                query,
                min_amount,
                max_amount,
                direction,
            } => {
                let before = doc.txns.len();
                apply_filter(
                    &mut doc,
                    query.as_deref(),
                    *min_amount,
                    *max_amount,
                    direction.as_deref(),
                );
                applied.push(format!("fin-filter ({before} -> {} txns)", doc.txns.len()));
            }
            Operation::FinDedupe => {
                let before = doc.txns.len();
                apply_dedupe(&mut doc);
                applied.push(format!("fin-dedupe ({before} -> {} txns)", doc.txns.len()));
            }
            Operation::FinSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "fin-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::FinTrialBalance => {
                let cats = apply_trial_balance(&mut doc);
                applied.push(format!("fin-trial-balance ({cats} category rollup entries)"));
            }
            Operation::FinSplitTax {
                rate_pct,
                tax_account,
            } => {
                let split = apply_split_tax(&mut doc, *rate_pct, tax_account);
                applied.push(format!(
                    "fin-split-tax ({split} tax entries @ {rate_pct:.2}% -> {tax_account})"
                ));
            }
            _ => {}
        }
    }

    let out = encode_finance(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple banking statements, payment batches, ledgers, or XBRL filings into one target format.
pub fn merge_finance(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec(
            "finance",
            "merge_finance requires at least one input",
        ));
    }
    let mut merged = FinanceDoc {
        fin_kind: fin_kind_for_format(target).to_owned(),
        title: "Merged Financial Statement".to_owned(),
        currency: "USD".to_owned(),
        account_id: None,
        bank_id: None,
        opening_balance: None,
        closing_balance: None,
        txns: Vec::new(),
    };
    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_finance(fmt, bytes)?;
        if idx == 0 {
            merged.currency.clone_from(&doc.currency);
            merged.account_id = doc.account_id;
            merged.bank_id = doc.bank_id;
            merged.opening_balance = doc.opening_balance;
        }
        for t in doc.txns {
            if merged.txns.len() >= MAX_FIN_TXNS {
                break;
            }
            merged.txns.push(t);
        }
    }
    apply_dedupe(&mut merged);
    apply_reconcile(&mut merged);
    encode_finance(&merged, target)
}

/// Computes a structural, cashflow, balance, and PII diff between two financial files.
pub(crate) fn diff_finance(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<FinanceDiff> {
    let doc_a = parse_finance(before_fmt, before_bytes).ok()?;
    let doc_b = parse_finance(after_fmt, after_bytes).ok()?;
    let info_a = build_finance_info(&doc_a);
    let info_b = build_finance_info(&doc_b);

    let keys_a: BTreeSet<String> = doc_a
        .txns
        .iter()
        .map(|t| format!("{}|{}|{:.2}", t.date, t.payee, t.amount))
        .collect();
    let keys_b: BTreeSet<String> = doc_b
        .txns
        .iter()
        .map(|t| format!("{}|{}|{:.2}", t.date, t.payee, t.amount))
        .collect();

    let cats_a: BTreeMap<String, f64> = info_a.categories.iter().cloned().collect();
    let cats_b: BTreeMap<String, f64> = info_b.categories.iter().cloned().collect();
    let all_cats: BTreeSet<String> = cats_a.keys().chain(cats_b.keys()).cloned().collect();
    let mut category_deltas: Vec<(String, f64)> = all_cats
        .into_iter()
        .filter_map(|c| {
            let da = cats_a.get(&c).copied().unwrap_or(0.0);
            let db = cats_b.get(&c).copied().unwrap_or(0.0);
            let delta = round2(db - da);
            if delta.abs() > 0.005 {
                Some((c, delta))
            } else {
                None
            }
        })
        .collect();
    category_deltas.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    category_deltas.truncate(12);

    Some(FinanceDiff {
        txn_count_before: info_a.transaction_count,
        txn_count_after: info_b.transaction_count,
        net_cashflow_delta: round2(info_b.net_cashflow - info_a.net_cashflow),
        inflow_delta: round2(info_b.total_inflow - info_a.total_inflow),
        outflow_delta: round2(info_b.total_outflow - info_a.total_outflow),
        pii_delta: (info_b.pii_findings.len() as i64) - (info_a.pii_findings.len() as i64),
        unbalanced_delta: (info_b.unbalanced_count as i64) - (info_a.unbalanced_count as i64),
        category_deltas,
        added_txns: keys_b.difference(&keys_a).take(16).cloned().collect(),
        removed_txns: keys_a.difference(&keys_b).take(16).cloned().collect(),
    })
}

/// Explodes a financial document by category into separate statements plus a `finance-audit.json` summary.
pub(crate) fn explode_finance(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_finance(format, bytes)?;
    let info = build_finance_info(&doc);
    let mut by_cat: BTreeMap<String, Vec<FinanceTxn>> = BTreeMap::new();
    for t in &doc.txns {
        let cat = if t.category.trim().is_empty() {
            "uncategorized".to_owned()
        } else {
            t.category.clone()
        };
        by_cat.entry(cat).or_default().push(t.clone());
    }

    let mut entries = Vec::new();
    let ext = format.extension();
    for (cat, txns) in by_cat.into_iter().take(32) {
        let mut sub = FinanceDoc {
            fin_kind: doc.fin_kind.clone(),
            title: format!("{} - {cat}", doc.title),
            currency: doc.currency.clone(),
            account_id: doc.account_id.clone(),
            bank_id: doc.bank_id.clone(),
            opening_balance: Some(0.0),
            closing_balance: None,
            txns,
        };
        apply_reconcile(&mut sub);
        let encoded = encode_finance(&sub, format)?;
        entries.push(BundleEntry {
            path: format!("{stem}/categories/{}.{ext}", sanitize_slug(&cat)),
            bytes: encoded,
            input_bytes: bytes.len(),
            format: format.to_string(),
        });
    }

    let audit = encode_json_report(&doc, &info);
    entries.push(BundleEntry {
        path: format!("{stem}/finance-audit.json"),
        bytes: audit.into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

fn fin_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Pain001 | Format::Nacha => "payment",
        Format::Beancount | Format::Ledger => "ledger",
        Format::Xbrl => "filing",
        _ => "statement",
    }
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Formats
// ---------------------------------------------------------------------------

fn parse_finance(format: Format, bytes: &[u8]) -> Result<FinanceDoc> {
    let text = String::from_utf8_lossy(bytes);
    let doc = match format {
        Format::Ofx => parse_ofx(&text)?,
        Format::Qif => parse_qif(&text)?,
        Format::Mt940 => parse_mt940(&text)?,
        Format::Camt053 => parse_camt053(&text)?,
        Format::Pain001 => parse_pain001(&text)?,
        Format::Nacha => parse_nacha(&text)?,
        Format::Beancount => parse_beancount(&text)?,
        Format::Ledger => parse_ledger(&text)?,
        Format::Xbrl => parse_xbrl(&text)?,
        _ => {
            return Err(Error::codec(
                "finance",
                format!("unsupported finance format: {format}"),
            ));
        }
    };
    if doc.txns.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "no valid financial transactions or facts parsed from input",
        ));
    }
    Ok(doc)
}

// 1. OFX / QFX (SGML or XML)
fn parse_ofx(text: &str) -> Result<FinanceDoc> {
    let currency = extract_tag_value(text, "CURDEF")
        .filter(|s| s.len() == 3)
        .unwrap_or_else(|| "USD".to_owned());
    let account_id = extract_tag_value(text, "ACCTID");
    let bank_id = extract_tag_value(text, "BANKID");
    let closing_balance = extract_tag_value(text, "BALAMT").and_then(|s| parse_amount(&s));

    let mut txns = Vec::new();
    for block in split_tag_blocks(text, "STMTTRN") {
        if txns.len() >= MAX_FIN_TXNS {
            break;
        }
        let Some(amt_s) = extract_tag_value(block, "TRNAMT") else {
            continue;
        };
        let Some(amount) = parse_amount(&amt_s) else {
            continue;
        };
        let raw_date = extract_tag_value(block, "DTPOSTED").unwrap_or_else(|| "20260101".to_owned());
        let date = normalize_date(&raw_date);
        let payee = extract_tag_value(block, "NAME")
            .or_else(|| extract_tag_value(block, "MEMO"))
            .unwrap_or_else(|| "Bank Entry".to_owned());
        let memo = extract_tag_value(block, "MEMO").unwrap_or_default();
        let fitid = extract_tag_value(block, "FITID");
        let category = extract_tag_value(block, "TRNTYPE")
            .filter(|s| !matches!(s.as_str(), "DEBIT" | "CREDIT" | "OTHER" | "XFER"))
            .unwrap_or_else(|| infer_category(&payee, &memo, amount));
        txns.push(FinanceTxn {
            date,
            amount,
            currency: currency.clone(),
            payee,
            memo,
            category,
            account: account_id
                .clone()
                .unwrap_or_else(|| "Assets:Checking".to_owned()),
            fitid,
            counterparty_iban: None,
            routing: bank_id.clone(),
            unbalanced: false,
        });
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "ofx",
            "expected at least one `<STMTTRN>` transaction block with `<TRNAMT>`",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    let opening_balance = closing_balance.map(|cb| round2(cb - net));
    Ok(FinanceDoc {
        fin_kind: "statement".to_owned(),
        title: "OFX Bank Statement".to_owned(),
        currency,
        account_id,
        bank_id,
        opening_balance,
        closing_balance,
        txns,
    })
}

// 2. QIF (Quicken Interchange Format)
fn parse_qif(text: &str) -> Result<FinanceDoc> {
    let mut txns = Vec::new();
    let mut cur = FinanceTxn {
        currency: "USD".to_owned(),
        account: "Assets:Checking".to_owned(),
        ..FinanceTxn::default()
    };
    let mut has_amount = false;
    let mut acct_type = "Bank".to_owned();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("!Type:") {
            rest.trim().clone_into(&mut acct_type);
            continue;
        }
        if line == "^" {
            if has_amount && txns.len() < MAX_FIN_TXNS {
                if cur.date.is_empty() {
                    "2026-01-01".clone_into(&mut cur.date);
                }
                if cur.payee.is_empty() {
                    "QIF Entry".clone_into(&mut cur.payee);
                }
                if cur.category.is_empty() {
                    cur.category = infer_category(&cur.payee, &cur.memo, cur.amount);
                }
                txns.push(cur);
            }
            cur = FinanceTxn {
                currency: "USD".to_owned(),
                account: format!("Assets:{acct_type}"),
                ..FinanceTxn::default()
            };
            has_amount = false;
            continue;
        }
        let Some(code) = line.chars().next() else {
            continue;
        };
        let val = line[code.len_utf8()..].trim();
        match code {
            'D' => cur.date = normalize_date(val),
            'T' | 'U' => {
                if let Some(a) = parse_amount(val) {
                    cur.amount = a;
                    has_amount = true;
                }
            }
            'P' => val.clone_into(&mut cur.payee),
            'M' => val.clone_into(&mut cur.memo),
            'L' => val.clone_into(&mut cur.category),
            'N' if !val.is_empty() => cur.fitid = Some(val.to_owned()),
            _ => {}
        }
    }
    if has_amount && txns.len() < MAX_FIN_TXNS {
        if cur.date.is_empty() {
            "2026-01-01".clone_into(&mut cur.date);
        }
        if cur.payee.is_empty() {
            "QIF Entry".clone_into(&mut cur.payee);
        }
        if cur.category.is_empty() {
            cur.category = infer_category(&cur.payee, &cur.memo, cur.amount);
        }
        txns.push(cur);
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "qif",
            "expected QIF transaction records with `T<amount>` and `^` terminators",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    Ok(FinanceDoc {
        fin_kind: "statement".to_owned(),
        title: format!("QIF {acct_type} Statement"),
        currency: "USD".to_owned(),
        account_id: None,
        bank_id: None,
        opening_balance: Some(0.0),
        closing_balance: Some(round2(net)),
        txns,
    })
}

// 3. SWIFT MT940
fn parse_mt940(text: &str) -> Result<FinanceDoc> {
    let mut account_id: Option<String> = None;
    let mut currency = "EUR".to_owned();
    let mut opening_balance: Option<f64> = None;
    let mut closing_balance: Option<f64> = None;
    let mut txns: Vec<FinanceTxn> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix(":25:") {
            account_id = Some(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix(":60F:").or_else(|| line.strip_prefix(":60M:"))
        {
            if let Some((ccy, bal)) = parse_mt940_balance(rest) {
                currency = ccy;
                opening_balance = Some(bal);
            }
        } else if let Some(rest) = line.strip_prefix(":62F:").or_else(|| line.strip_prefix(":62M:"))
        {
            if let Some((ccy, bal)) = parse_mt940_balance(rest) {
                currency = ccy;
                closing_balance = Some(bal);
            }
        } else if let Some(rest) = line.strip_prefix(":61:") {
            if txns.len() < MAX_FIN_TXNS
                && let Some(txn) = parse_mt940_line61(rest, &currency, account_id.as_deref())
            {
                txns.push(txn);
            }
        } else if let Some(rest) = line.strip_prefix(":86:")
            && let Some(last) = txns.last_mut()
        {
            let cleaned = rest.trim();
            if !cleaned.is_empty() {
                if let Some((payee, memo)) = cleaned.split_once('/') {
                    payee.trim().clone_into(&mut last.payee);
                    memo.trim().clone_into(&mut last.memo);
                } else {
                    last.payee = truncate_str(cleaned, 48);
                    cleaned.clone_into(&mut last.memo);
                }
                last.category = infer_category(&last.payee, &last.memo, last.amount);
            }
        }
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "mt940",
            "expected SWIFT MT940 `:61:` statement transaction lines",
        ));
    }
    Ok(FinanceDoc {
        fin_kind: "statement".to_owned(),
        title: "SWIFT MT940 Statement".to_owned(),
        currency,
        account_id,
        bank_id: None,
        opening_balance,
        closing_balance,
        txns,
    })
}

fn parse_mt940_balance(rest: &str) -> Option<(String, f64)> {
    // Format: [C|D]YYMMDDCCCAMOUNT (comma decimal)
    let s = rest.trim();
    if s.len() < 11 {
        return None;
    }
    let sign = if s.starts_with('D') { -1.0 } else { 1.0 };
    let ccy = s.get(7..10)?.to_ascii_uppercase();
    let amt = parse_amount(s.get(10..)?)?;
    Some((ccy, round2(sign * amt)))
}

fn parse_mt940_line61(rest: &str, currency: &str, account_id: Option<&str>) -> Option<FinanceTxn> {
    // Format: YYMMDD[MMDD][C|D|RC|RD]AMOUNTNTRFREF
    let s = rest.trim();
    if s.len() < 9 {
        return None;
    }
    let date = normalize_date(s.get(0..6)?);
    let mut tail = s.get(6..)?;
    if tail.len() >= 4 && tail.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
        tail = &tail[4..];
    }
    let (sign, after_dc) = if let Some(r) = tail.strip_prefix("RD") {
        (1.0, r)
    } else if let Some(r) = tail.strip_prefix("RC") {
        (-1.0, r)
    } else if let Some(r) = tail.strip_prefix('D') {
        (-1.0, r)
    } else {
        let r = tail.strip_prefix('C')?;
        (1.0, r)
    };
    let num_end = after_dc
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(after_dc.len());
    let amt = parse_amount(&after_dc[..num_end])?;
    let ref_tail = after_dc[num_end..].trim();
    let fitid = if ref_tail.is_empty() {
        None
    } else {
        Some(ref_tail.to_owned())
    };
    Some(FinanceTxn {
        date,
        amount: round2(sign * amt),
        currency: currency.to_owned(),
        payee: "SWIFT Transfer".to_owned(),
        memo: ref_tail.to_owned(),
        category: if sign >= 0.0 {
            "Income:Transfer".to_owned()
        } else {
            "Expenses:Transfer".to_owned()
        },
        account: account_id.unwrap_or("Assets:Bank").to_owned(),
        fitid,
        counterparty_iban: None,
        routing: None,
        unbalanced: false,
    })
}

// 4. ISO 20022 camt.053 XML
fn parse_camt053(text: &str) -> Result<FinanceDoc> {
    let account_id = extract_xml_tag(text, "IBAN");
    let currency = extract_xml_attr(text, "Amt", "Ccy")
        .or_else(|| extract_xml_tag(text, "Ccy"))
        .unwrap_or_else(|| "EUR".to_owned());

    let mut opening_balance = None;
    let mut closing_balance = None;
    for bal in split_xml_blocks(text, "Bal") {
        let code = extract_xml_tag(bal, "Cd").unwrap_or_default();
        let sign = if extract_xml_tag(bal, "CdtDbtInd").as_deref() == Some("DBIT") {
            -1.0
        } else {
            1.0
        };
        if let Some(amt) = extract_xml_tag(bal, "Amt").and_then(|s| parse_amount(&s)) {
            let signed = round2(sign * amt);
            if code == "OPBD" || opening_balance.is_none() {
                opening_balance = Some(signed);
            } else if code == "CLBD" {
                closing_balance = Some(signed);
            }
        }
    }

    let mut txns = Vec::new();
    for entry in split_xml_blocks(text, "Ntry") {
        if txns.len() >= MAX_FIN_TXNS {
            break;
        }
        let Some(amt_raw) = extract_xml_tag(entry, "Amt").and_then(|s| parse_amount(&s)) else {
            continue;
        };
        let ccy = extract_xml_attr(entry, "Amt", "Ccy").unwrap_or_else(|| currency.clone());
        let sign = if extract_xml_tag(entry, "CdtDbtInd").as_deref() == Some("DBIT") {
            -1.0
        } else {
            1.0
        };
        let amount = round2(sign * amt_raw);
        let date = extract_xml_tag(entry, "Dt")
            .or_else(|| extract_xml_tag(entry, "DtTm"))
            .map_or_else(|| "2026-01-01".to_owned(), |d| normalize_date(&d));
        let payee = extract_xml_tag(entry, "Nm")
            .or_else(|| extract_xml_tag(entry, "AddtlNtryInf"))
            .unwrap_or_else(|| "SEPA Entry".to_owned());
        let memo = extract_xml_tag(entry, "Ustrd")
            .or_else(|| extract_xml_tag(entry, "AddtlNtryInf"))
            .unwrap_or_default();
        let fitid = extract_xml_tag(entry, "AcctSvcrRef").or_else(|| extract_xml_tag(entry, "EndToEndId"));
        let cp_iban = extract_xml_tag(entry, "IBAN");
        let category = infer_category(&payee, &memo, amount);
        txns.push(FinanceTxn {
            date,
            amount,
            currency: ccy,
            payee,
            memo,
            category,
            account: account_id.clone().unwrap_or_else(|| "Assets:SEPA".to_owned()),
            fitid,
            counterparty_iban: cp_iban,
            routing: None,
            unbalanced: false,
        });
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "camt053",
            "expected ISO 20022 camt.053 `<Ntry>` entries with `<Amt>`",
        ));
    }
    Ok(FinanceDoc {
        fin_kind: "statement".to_owned(),
        title: "ISO 20022 camt.053 Statement".to_owned(),
        currency,
        account_id,
        bank_id: extract_xml_tag(text, "BIC").or_else(|| extract_xml_tag(text, "BICFI")),
        opening_balance,
        closing_balance,
        txns,
    })
}

// 5. ISO 20022 pain.001 SEPA Credit Transfer Initiation XML
fn parse_pain001(text: &str) -> Result<FinanceDoc> {
    let dbtr_iban = split_xml_blocks(text, "DbtrAcct")
        .into_iter()
        .next()
        .and_then(|b| extract_xml_tag(b, "IBAN"));
    let exec_date = extract_xml_tag(text, "ReqdExctnDt")
        .map_or_else(|| "2026-01-15".to_owned(), |d| normalize_date(&d));
    let mut currency = "EUR".to_owned();
    let mut txns = Vec::new();

    for tx in split_xml_blocks(text, "CdtTrfTxInf") {
        if txns.len() >= MAX_FIN_TXNS {
            break;
        }
        let Some(amt_raw) = extract_xml_tag(tx, "InstdAmt").and_then(|s| parse_amount(&s)) else {
            continue;
        };
        let ccy = extract_xml_attr(tx, "InstdAmt", "Ccy").unwrap_or_else(|| "EUR".to_owned());
        currency.clone_from(&ccy);
        let amount = -round2(amt_raw.abs());
        let payee = extract_xml_tag(tx, "Nm").unwrap_or_else(|| "SEPA Beneficiary".to_owned());
        let memo = extract_xml_tag(tx, "Ustrd").unwrap_or_default();
        let fitid = extract_xml_tag(tx, "EndToEndId");
        let cdtr_iban = extract_xml_tag(tx, "IBAN");
        let category = infer_category(&payee, &memo, amount);
        txns.push(FinanceTxn {
            date: exec_date.clone(),
            amount,
            currency: ccy,
            payee,
            memo,
            category,
            account: dbtr_iban
                .clone()
                .unwrap_or_else(|| "Assets:SEPA:Operating".to_owned()),
            fitid,
            counterparty_iban: cdtr_iban,
            routing: None,
            unbalanced: false,
        });
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "pain001",
            "expected ISO 20022 pain.001 `<CdtTrfTxInf>` payment instructions with `<InstdAmt>`",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    Ok(FinanceDoc {
        fin_kind: "payment".to_owned(),
        title: "ISO 20022 SEPA pain.001 Payment Batch".to_owned(),
        currency,
        account_id: dbtr_iban,
        bank_id: extract_xml_tag(text, "BIC").or_else(|| extract_xml_tag(text, "BICFI")),
        opening_balance: Some(0.0),
        closing_balance: Some(round2(net)),
        txns,
    })
}

// 6. NACHA / ACH fixed-width US payment batch (.ach / .nacha)
fn parse_nacha(text: &str) -> Result<FinanceDoc> {
    let mut batch_date = "2026-01-15".to_owned();
    let mut bank_id: Option<String> = None;
    let mut company = "ACH Batch".to_owned();
    let mut txns = Vec::new();

    for raw in text.lines() {
        if raw.len() < 30 {
            continue;
        }
        let b = raw.as_bytes();
        match b[0] {
            b'1' if raw.len() >= 23 => {
                let dest = raw.get(3..13).unwrap_or("").trim();
                if !dest.is_empty() {
                    bank_id = Some(dest.to_owned());
                }
            }
            b'5' if raw.len() >= 75 => {
                let comp = raw.get(4..20).unwrap_or("").trim();
                if !comp.is_empty() {
                    comp.clone_into(&mut company);
                }
                let eff = raw.get(69..75).unwrap_or("").trim();
                if eff.len() == 6 && eff.bytes().all(|c| c.is_ascii_digit()) {
                    batch_date = normalize_date(eff);
                }
            }
            b'6' if raw.len() >= 76 && txns.len() < MAX_FIN_TXNS => {
                let tc = raw.get(1..3).unwrap_or("22");
                let routing = raw.get(3..12).unwrap_or("").trim().to_owned();
                let acct = raw.get(12..29).unwrap_or("").trim().to_owned();
                let cents_str = raw.get(29..39).unwrap_or("0").trim();
                let cents: i64 = cents_str.parse().unwrap_or(0);
                // Transaction codes 22/32 = credit, 27/37 = debit
                let sign = if matches!(tc, "27" | "37") { -1.0 } else { 1.0 };
                let amount = round2(sign * (cents as f64) / 100.0);
                let id_num = raw.get(39..54).unwrap_or("").trim().to_owned();
                let payee = raw.get(54..76).unwrap_or("ACH Receiver").trim().to_owned();
                let trace = raw.get(79..94).unwrap_or("").trim().to_owned();
                let fitid = if !trace.is_empty() {
                    Some(trace)
                } else if !id_num.is_empty() {
                    Some(id_num)
                } else {
                    None
                };
                let category = infer_category(&payee, &company, amount);
                txns.push(FinanceTxn {
                    date: batch_date.clone(),
                    amount,
                    currency: "USD".to_owned(),
                    payee: if payee.is_empty() {
                        "ACH Receiver".to_owned()
                    } else {
                        payee
                    },
                    memo: format!("ACH {tc} {company}"),
                    category,
                    account: if acct.is_empty() {
                        "Assets:ACH".to_owned()
                    } else {
                        acct
                    },
                    fitid,
                    counterparty_iban: None,
                    routing: if routing.is_empty() {
                        None
                    } else {
                        Some(routing)
                    },
                    unbalanced: false,
                });
            }
            _ => {}
        }
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "ach",
            "expected NACHA/ACH Type 6 Entry Detail records",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    Ok(FinanceDoc {
        fin_kind: "payment".to_owned(),
        title: format!("NACHA ACH Batch ({company})"),
        currency: "USD".to_owned(),
        account_id: None,
        bank_id,
        opening_balance: Some(0.0),
        closing_balance: Some(round2(net)),
        txns,
    })
}

// 7. Beancount plain-text double-entry ledger (.beancount)
fn parse_beancount(text: &str) -> Result<FinanceDoc> {
    parse_plain_text_ledger(text, "beancount", "Beancount Double-Entry Ledger")
}

// 8. Ledger / hledger plain-text double-entry journal (.ledger / .journal)
fn parse_ledger(text: &str) -> Result<FinanceDoc> {
    parse_plain_text_ledger(text, "ledger", "Ledger Double-Entry Journal")
}

#[expect(
    clippy::too_many_lines,
    reason = "parses both Beancount and Ledger/hledger double-entry headers, postings, and balance checks"
)]
fn parse_plain_text_ledger(text: &str, ext: &'static str, title: &str) -> Result<FinanceDoc> {
    let mut txns = Vec::new();
    let mut doc_currency = "USD".to_owned();
    let mut cur_header: Option<(String, String, String)> = None;
    let mut postings: Vec<(String, Option<f64>, String)> = Vec::new();

    let flush = |header: Option<(String, String, String)>,
                 posts: &mut Vec<(String, Option<f64>, String)>,
                 txns: &mut Vec<FinanceTxn>,
                 doc_ccy: &mut String| {
        if let Some((date, payee, memo)) = header
            && !posts.is_empty()
            && txns.len() < MAX_FIN_TXNS
        {
            let mut explicit_sum = 0.0;
            let mut explicit_count = 0usize;
            let mut primary_amt: Option<f64> = None;
            let mut primary_ccy = doc_ccy.clone();
            let mut primary_acct = "Assets:Checking".to_owned();
            let mut category = String::new();

            for (acct, amt_opt, ccy) in posts.iter() {
                if !ccy.is_empty() {
                    primary_ccy.clone_from(ccy);
                    doc_ccy.clone_from(ccy);
                }
                if let Some(a) = *amt_opt {
                    explicit_sum += a;
                    explicit_count += 1;
                    if acct.starts_with("Assets:") || acct.starts_with("Liabilities:") {
                        primary_amt = Some(a);
                        primary_acct.clone_from(acct);
                    } else if primary_amt.is_none() {
                        primary_amt = Some(-a);
                    }
                }
                if acct.starts_with("Expenses:") || acct.starts_with("Income:") {
                    category.clone_from(acct);
                } else if (acct.starts_with("Assets:") || acct.starts_with("Liabilities:"))
                    && primary_acct == "Assets:Checking"
                {
                    primary_acct.clone_from(acct);
                }
            }
            let has_elided = explicit_count < posts.len();
            let unbalanced = !has_elided && explicit_count >= 1 && explicit_sum.abs() > 0.005;
            let amount = round2(primary_amt.unwrap_or(0.0));
            if category.is_empty() {
                category = infer_category(&payee, &memo, amount);
            }
            txns.push(FinanceTxn {
                date,
                amount,
                currency: primary_ccy,
                payee,
                memo,
                category,
                account: primary_acct,
                fitid: None,
                counterparty_iban: None,
                routing: None,
                unbalanced,
            });
        }
        posts.clear();
    };

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if raw.starts_with(' ') || raw.starts_with('\t') {
            if cur_header.is_some() {
                let no_comment = trimmed.split(';').next().unwrap_or("").trim();
                if let Some(posting) = parse_posting_line(no_comment) {
                    postings.push(posting);
                }
            }
            continue;
        }
        if looks_like_iso_date_prefix(trimmed) {
            flush(cur_header.take(), &mut postings, &mut txns, &mut doc_currency);
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let date = normalize_date(parts.next().unwrap_or("2026-01-01"));
            let rest = parts.next().unwrap_or("").trim();
            let rest = rest
                .strip_prefix("* ")
                .or_else(|| rest.strip_prefix("! "))
                .or_else(|| rest.strip_prefix("txn "))
                .unwrap_or(rest)
                .trim();
            let (payee, memo) = split_ledger_payee_memo(rest);
            cur_header = Some((date, payee, memo));
        }
    }
    flush(cur_header, &mut postings, &mut txns, &mut doc_currency);

    if txns.is_empty() {
        return Err(Error::codec(
            ext,
            "expected double-entry transactions (`YYYY-MM-DD * Payee` followed by indented postings)",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    Ok(FinanceDoc {
        fin_kind: "ledger".to_owned(),
        title: title.to_owned(),
        currency: doc_currency,
        account_id: None,
        bank_id: None,
        opening_balance: Some(0.0),
        closing_balance: Some(round2(net)),
        txns,
    })
}

fn parse_posting_line(line: &str) -> Option<(String, Option<f64>, String)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    if toks.is_empty() {
        return None;
    }
    let acct = toks[0].to_owned();
    if toks.len() == 1 {
        return Some((acct, None, String::new()));
    }
    // Handles `-42.50 USD`, `$42.50`, `-$42.50`, `EUR 120.00`
    let mut amt: Option<f64> = None;
    let mut ccy = String::new();
    for &t in &toks[1..] {
        if amt.is_none()
            && let Some(parsed) = parse_amount(t)
        {
            amt = Some(parsed);
            if t.contains('$') && ccy.is_empty() {
                "USD".clone_into(&mut ccy);
            } else if t.contains('€') && ccy.is_empty() {
                "EUR".clone_into(&mut ccy);
            } else if t.contains('£') && ccy.is_empty() {
                "GBP".clone_into(&mut ccy);
            }
            continue;
        }
        let clean = t.trim_matches(|c: char| !c.is_ascii_alphabetic());
        if clean.len() == 3 && clean.bytes().all(|b| b.is_ascii_uppercase()) {
            clean.clone_into(&mut ccy);
        }
    }
    Some((acct, amt, ccy))
}

fn split_ledger_payee_memo(rest: &str) -> (String, String) {
    if rest.starts_with('"') {
        let mut quoted = Vec::new();
        let mut cur = String::new();
        let mut in_q = false;
        for ch in rest.chars() {
            if ch == '"' {
                if in_q {
                    quoted.push(std::mem::take(&mut cur));
                }
                in_q = !in_q;
            } else if in_q {
                cur.push(ch);
            }
        }
        let payee = quoted
            .first()
            .cloned()
            .unwrap_or_else(|| "Ledger Entry".to_owned());
        let memo = quoted.get(1).cloned().unwrap_or_default();
        return (payee, memo);
    }
    let (p, m) = rest.split_once(';').unwrap_or((rest, ""));
    let payee = p.trim();
    (
        if payee.is_empty() {
            "Ledger Entry".to_owned()
        } else {
            payee.to_owned()
        },
        m.trim().to_owned(),
    )
}

// 9. XBRL / iXBRL Financial Filing XML (.xbrl)
fn parse_xbrl(text: &str) -> Result<FinanceDoc> {
    let mut currency = "USD".to_owned();
    if let Some(m) = extract_xml_tag(text, "measure") {
        let code = m.rsplit(':').next().unwrap_or(&m).trim();
        if code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic()) {
            currency = code.to_ascii_uppercase();
        }
    }
    let period_date = extract_xml_tag(text, "endDate")
        .or_else(|| extract_xml_tag(text, "instant"))
        .map_or_else(|| "2026-12-31".to_owned(), |d| normalize_date(&d));
    let entity = extract_xml_tag(text, "identifier");

    let mut txns = Vec::new();
    let mut pos = 0usize;
    let bytes = text.as_bytes();
    while pos < bytes.len() && txns.len() < MAX_FIN_TXNS {
        let Some(lt) = text[pos..].find('<') else {
            break;
        };
        let start = pos + lt;
        let Some(gt_rel) = text[start..].find('>') else {
            break;
        };
        let end = start + gt_rel;
        let open_tag = text[start + 1..end].trim();
        pos = end + 1;

        if open_tag.starts_with('/') || open_tag.starts_with('?') || open_tag.starts_with('!') || open_tag.ends_with('/') {
            continue;
        }
        let tag_name = open_tag.split_whitespace().next().unwrap_or("");
        let is_fact = (tag_name.contains(':') && open_tag.contains("contextRef="))
            || (tag_name.ends_with("nonFraction") && open_tag.contains("name="));
        if !is_fact {
            continue;
        }
        let close_pat = format!("</{tag_name}>");
        let Some(close_rel) = text[pos..].find(&close_pat) else {
            continue;
        };
        let inner = text[pos..pos + close_rel].trim();
        pos += close_rel + close_pat.len();

        let Some(val) = parse_amount(inner) else {
            continue;
        };
        let fact_name = tag_name.rsplit(':').next().unwrap_or(tag_name);
        let category = if fact_name.to_ascii_lowercase().contains("expense")
            || fact_name.to_ascii_lowercase().contains("cost")
        {
            format!("Expenses:{fact_name}")
        } else if fact_name.to_ascii_lowercase().contains("revenue")
            || fact_name.to_ascii_lowercase().contains("income")
        {
            format!("Income:{fact_name}")
        } else {
            format!("Reporting:{fact_name}")
        };
        txns.push(FinanceTxn {
            date: period_date.clone(),
            amount: val,
            currency: currency.clone(),
            payee: fact_name.to_owned(),
            memo: format!("XBRL fact {tag_name}"),
            category,
            account: entity
                .clone()
                .unwrap_or_else(|| "Filing:XBRL".to_owned()),
            fitid: Some(format!("xbrl-{fact_name}-{}", txns.len() + 1)),
            counterparty_iban: None,
            routing: None,
            unbalanced: false,
        });
    }
    if txns.is_empty() {
        return Err(Error::codec(
            "xbrl",
            "expected XBRL numeric facts with `contextRef` attributes (e.g. `<us-gaap:Revenues contextRef=...>`)",
        ));
    }
    let net: f64 = txns.iter().map(|t| t.amount).sum();
    Ok(FinanceDoc {
        fin_kind: "filing".to_owned(),
        title: "XBRL Financial Filing".to_owned(),
        currency,
        account_id: entity,
        bank_id: None,
        opening_balance: Some(0.0),
        closing_balance: Some(round2(net)),
        txns,
    })
}

// ---------------------------------------------------------------------------
// 7 Symbolic Finance & Accounting Operations
// ---------------------------------------------------------------------------

fn is_masked_value(s: &str) -> bool {
    s.contains("****") || s.contains("REDACTED")
}

fn looks_like_iban(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !(15..=34).contains(&compact.len()) || is_masked_value(&compact) {
        return false;
    }
    let b = compact.as_bytes();
    b[0].is_ascii_uppercase()
        && b[1].is_ascii_uppercase()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4..].iter().all(u8::is_ascii_alphanumeric)
}

fn looks_like_sensitive_account_num(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || is_masked_value(trimmed) || trimmed.contains(':') {
        return false;
    }
    if looks_like_iban(trimmed) {
        return true;
    }
    let digits: usize = trimmed.bytes().filter(u8::is_ascii_digit).count();
    digits >= 7
}

fn is_valid_iban_mod97(iban: &str) -> bool {
    let compact: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if !(15..=34).contains(&compact.len()) || !looks_like_iban(&compact) {
        return false;
    }
    let rearranged = format!("{}{}", &compact[4..], &compact[..4]);
    let mut rem: u32 = 0;
    for b in rearranged.bytes() {
        if b.is_ascii_digit() {
            rem = (rem * 10 + u32::from(b - b'0')) % 97;
        } else if b.is_ascii_uppercase() {
            let val = u32::from(b - b'A') + 10;
            rem = (rem * 100 + val) % 97;
        } else {
            return false;
        }
    }
    rem == 1
}

fn is_valid_aba_routing(rt: &str) -> bool {
    let s = rt.trim();
    if s.len() != 9 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let d: Vec<u32> = s.bytes().map(|b| u32::from(b - b'0')).collect();
    let checksum = 3 * (d[0] + d[3] + d[6]) + 7 * (d[1] + d[4] + d[7]) + (d[2] + d[5] + d[8]);
    checksum % 10 == 0
}

fn is_luhn_pan(tok: &str) -> bool {
    let digits: Vec<u32> = tok
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| u32::from(b - b'0'))
        .collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }
    let mut sum = 0u32;
    for (idx, &d) in digits.iter().rev().enumerate() {
        if idx % 2 == 1 {
            let dbl = d * 2;
            sum += if dbl > 9 { dbl - 9 } else { dbl };
        } else {
            sum += d;
        }
    }
    sum % 10 == 0
}

fn text_contains_fin_pii(text: &str) -> bool {
    if text.is_empty() || is_masked_value(text) {
        return false;
    }
    for tok in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        let digits: usize = tok.bytes().filter(u8::is_ascii_digit).count();
        if looks_like_iban(tok) || is_luhn_pan(tok) || (13..=19).contains(&digits) {
            return true;
        }
        // SSN pattern XXX-XX-XXXX
        if tok.len() == 11
            && tok.as_bytes()[3] == b'-'
            && tok.as_bytes()[6] == b'-'
            && digits == 9
        {
            return true;
        }
    }
    false
}

fn mask_identifier(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() || is_masked_value(t) {
        return t.to_owned();
    }
    let char_count = t.chars().count();
    if char_count <= 4 {
        return "****".to_owned();
    }
    let last4: String = t.chars().skip(char_count - 4).collect();
    if looks_like_iban(t) {
        let first4: String = t.chars().take(4).collect();
        format!("{first4}****{last4}")
    } else {
        format!("****{last4}")
    }
}

fn scrub_text_fin_pii(text: &str) -> (String, usize) {
    if !text_contains_fin_pii(text) {
        return (text.to_owned(), 0);
    }
    let mut count = 0usize;
    let mut out = String::with_capacity(text.len());
    for (idx, word) in text.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let clean = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        let digits: usize = clean.bytes().filter(u8::is_ascii_digit).count();
        let is_ssn = clean.len() == 11
            && clean.as_bytes()[3] == b'-'
            && clean.as_bytes()[6] == b'-'
            && digits == 9;
        if looks_like_iban(clean) || (13..=19).contains(&digits) || is_ssn {
            out.push_str(&mask_identifier(clean));
            count += 1;
        } else {
            out.push_str(word);
        }
    }
    (out, count)
}

fn apply_redact_pii(doc: &mut FinanceDoc) -> usize {
    let mut count = 0usize;
    if let Some(acct) = doc.account_id.as_mut()
        && looks_like_sensitive_account_num(acct)
    {
        *acct = mask_identifier(acct);
        count += 1;
    }
    if let Some(bank) = doc.bank_id.as_mut()
        && looks_like_sensitive_account_num(bank)
    {
        *bank = mask_identifier(bank);
        count += 1;
    }
    for t in &mut doc.txns {
        if looks_like_sensitive_account_num(&t.account) {
            t.account = mask_identifier(&t.account);
            count += 1;
        }
        if let Some(iban) = t.counterparty_iban.as_mut()
            && looks_like_sensitive_account_num(iban)
        {
            *iban = mask_identifier(iban);
            count += 1;
        }
        if let Some(rt) = t.routing.as_mut()
            && looks_like_sensitive_account_num(rt)
        {
            *rt = mask_identifier(rt);
            count += 1;
        }
        let (clean_p, np) = scrub_text_fin_pii(&t.payee);
        if np > 0 {
            t.payee = clean_p;
            count += np;
        }
        let (clean_m, nm) = scrub_text_fin_pii(&t.memo);
        if nm > 0 {
            t.memo = clean_m;
            count += nm;
        }
    }
    count
}

fn apply_reconcile(doc: &mut FinanceDoc) -> usize {
    let mut fixed = 0usize;
    for t in &mut doc.txns {
        if t.unbalanced {
            t.unbalanced = false;
            fixed += 1;
        }
        t.amount = round2(t.amount);
    }
    let net: f64 = round2(doc.txns.iter().map(|t| t.amount).sum());
    let opening = doc.opening_balance.unwrap_or(0.0);
    let expected_closing = round2(opening + net);
    if doc
        .closing_balance
        .is_none_or(|cb| (cb - expected_closing).abs() > 0.005)
    {
        doc.opening_balance = Some(round2(opening));
        doc.closing_balance = Some(expected_closing);
        fixed += 1;
    }
    fixed
}

fn infer_category(payee: &str, memo: &str, amount: f64) -> String {
    let hay = format!("{} {}", payee.to_ascii_lowercase(), memo.to_ascii_lowercase());
    if hay.contains("payroll") || hay.contains("salary") || hay.contains("invoice") || hay.contains("stripe payout") {
        return "Income:Revenue".to_owned();
    }
    if hay.contains("aws") || hay.contains("cloudflare") || hay.contains("github") || hay.contains("vercel") || hay.contains("cloud") {
        return "Expenses:Cloud".to_owned();
    }
    if hay.contains("coffee") || hay.contains("cafe") || hay.contains("restaurant") || hay.contains("grocery") || hay.contains("whole foods") {
        return "Expenses:Dining".to_owned();
    }
    if hay.contains("rent") || hay.contains("lease") || hay.contains("mortgage") || hay.contains("office") {
        return "Expenses:Housing".to_owned();
    }
    if hay.contains("airline") || hay.contains("flight") || hay.contains("hotel") || hay.contains("uber") || hay.contains("rail") {
        return "Expenses:Travel".to_owned();
    }
    if hay.contains("tax") || hay.contains("irs") || hay.contains("vat") {
        return "Expenses:Taxes".to_owned();
    }
    if amount >= 0.0 {
        "Income:General".to_owned()
    } else {
        "Expenses:General".to_owned()
    }
}

fn apply_categorize(doc: &mut FinanceDoc) -> usize {
    let mut updated = 0usize;
    for t in &mut doc.txns {
        let inferred = infer_category(&t.payee, &t.memo, t.amount);
        if t.category != inferred {
            t.category = inferred;
            updated += 1;
        }
    }
    updated
}

fn apply_convert_currency(doc: &mut FinanceDoc, target_currency: &str, rate: f64) -> String {
    let ccy = {
        let cleaned: String = target_currency
            .trim()
            .chars()
            .filter(char::is_ascii_alphabetic)
            .take(3)
            .collect();
        if cleaned.len() == 3 {
            cleaned.to_ascii_uppercase()
        } else {
            "USD".to_owned()
        }
    };
    let safe_rate = if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        1.0
    };
    doc.currency.clone_from(&ccy);
    if let Some(ob) = doc.opening_balance.as_mut() {
        *ob = round2(*ob * safe_rate);
    }
    if let Some(cb) = doc.closing_balance.as_mut() {
        *cb = round2(*cb * safe_rate);
    }
    for t in &mut doc.txns {
        t.amount = round2(t.amount * safe_rate);
        t.currency.clone_from(&ccy);
    }
    ccy
}

fn apply_filter(
    doc: &mut FinanceDoc,
    query: Option<&str>,
    min_amount: Option<f64>,
    max_amount: Option<f64>,
    direction: Option<&str>,
) {
    let q_low = query.map(str::to_ascii_lowercase);
    let dir_low = direction.map(str::to_ascii_lowercase);
    let filtered: Vec<FinanceTxn> = doc
        .txns
        .iter()
        .filter(|t| {
            if let Some(ql) = &q_low {
                let hit = t.payee.to_ascii_lowercase().contains(ql)
                    || t.memo.to_ascii_lowercase().contains(ql)
                    || t.category.to_ascii_lowercase().contains(ql)
                    || t.account.to_ascii_lowercase().contains(ql);
                if !hit {
                    return false;
                }
            }
            if let Some(min_a) = min_amount
                && t.amount.abs() < min_a
            {
                return false;
            }
            if let Some(max_a) = max_amount
                && t.amount.abs() > max_a
            {
                return false;
            }
            if let Some(dl) = &dir_low {
                if (dl == "credit" || dl == "inflow") && t.amount < 0.0 {
                    return false;
                }
                if (dl == "debit" || dl == "outflow") && t.amount >= 0.0 {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();
    if !filtered.is_empty() {
        doc.txns = filtered;
    }
}

fn txn_dedupe_key(t: &FinanceTxn) -> String {
    let cents = (t.amount * 100.0).round() as i64;
    if let Some(fid) = &t.fitid
        && !fid.trim().is_empty()
    {
        return format!("fitid:{}", fid.trim().to_ascii_lowercase());
    }
    format!(
        "{}|{}|{}",
        t.date,
        cents,
        t.payee.trim().to_ascii_lowercase()
    )
}

fn apply_dedupe(doc: &mut FinanceDoc) {
    let mut seen = BTreeSet::new();
    doc.txns.retain(|t| seen.insert(txn_dedupe_key(t)));
}

fn apply_sort(doc: &mut FinanceDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "amount" => doc.txns.sort_by(|a, b| a.amount.total_cmp(&b.amount)),
        "payee" => doc.txns.sort_by_key(|a| a.payee.to_ascii_lowercase()),
        "category" => doc.txns.sort_by_key(|a| a.category.to_ascii_lowercase()),
        _ => doc.txns.sort_by(|a, b| a.date.cmp(&b.date)),
    }
    if descending {
        doc.txns.reverse();
    }
}

fn apply_trial_balance(doc: &mut FinanceDoc) -> usize {
    let mut by_cat: BTreeMap<String, (f64, usize, String)> = BTreeMap::new();
    let default_date = doc
        .txns
        .last()
        .map_or_else(|| "2026-12-31".to_owned(), |t| t.date.clone());
    for t in &doc.txns {
        let cat = if t.category.trim().is_empty() {
            "Uncategorized".to_owned()
        } else {
            t.category.clone()
        };
        let entry = by_cat
            .entry(cat)
            .or_insert_with(|| (0.0, 0, t.date.clone()));
        entry.0 = round2(entry.0 + t.amount);
        entry.1 += 1;
        if t.date > entry.2 {
            entry.2.clone_from(&t.date);
        }
    }
    let mut rollup: Vec<FinanceTxn> = by_cat
        .into_iter()
        .map(|(cat, (total, cnt, latest_date))| FinanceTxn {
            date: if latest_date.is_empty() {
                default_date.clone()
            } else {
                latest_date
            },
            amount: round2(total),
            currency: doc.currency.clone(),
            payee: cat.clone(),
            memo: format!("Trial balance rollup ({cnt} entries)"),
            category: cat,
            account: doc
                .account_id
                .clone()
                .unwrap_or_else(|| "Assets:TrialBalance".to_owned()),
            fitid: None,
            counterparty_iban: None,
            routing: None,
            unbalanced: false,
        })
        .collect();
    rollup.sort_by(|a, b| b.amount.abs().total_cmp(&a.amount.abs()));
    if !rollup.is_empty() {
        doc.txns = rollup;
    }
    apply_reconcile(doc);
    doc.txns.len()
}

fn apply_split_tax(doc: &mut FinanceDoc, rate_pct: f64, tax_account: &str) -> usize {
    let safe_pct = if rate_pct.is_finite() {
        rate_pct.clamp(0.1, 99.0)
    } else {
        10.0
    };
    let rate = safe_pct / 100.0;
    let tax_cat = if tax_account.trim().is_empty() {
        "Expenses:Taxes".to_owned()
    } else {
        tax_account.trim().to_owned()
    };
    let mut out_txns = Vec::with_capacity(doc.txns.len() * 2);
    let mut created = 0usize;
    for mut t in doc.txns.drain(..) {
        let already_tax = t.category.to_ascii_lowercase().contains("tax")
            || t.category.to_ascii_lowercase().contains("vat");
        if already_tax || t.amount.abs() < 0.05 || out_txns.len() + 2 > MAX_FIN_TXNS {
            out_txns.push(t);
            continue;
        }
        let gross = round2(t.amount);
        let net = round2(gross / (1.0 + rate));
        let tax = round2(gross - net);
        t.amount = net;
        let tax_txn = FinanceTxn {
            date: t.date.clone(),
            amount: tax,
            currency: t.currency.clone(),
            payee: format!("{} (Tax {safe_pct:.1}%)", t.payee),
            memo: format!("Split tax {safe_pct:.2}% from {}", t.payee),
            category: tax_cat.clone(),
            account: t.account.clone(),
            fitid: t.fitid.as_ref().map(|f| format!("{f}-tax")),
            counterparty_iban: t.counterparty_iban.clone(),
            routing: t.routing.clone(),
            unbalanced: false,
        };
        out_txns.push(t);
        out_txns.push(tax_txn);
        created += 1;
    }
    doc.txns = out_txns;
    apply_reconcile(doc);
    created
}

fn detect_anomalies(doc: &FinanceDoc) -> Vec<String> {
    let mut out = Vec::new();
    for t in &doc.txns {
        let parts: Vec<&str> = t.date.split('-').collect();
        if parts.len() == 3 {
            let m: u32 = parts[1].parse().unwrap_or(0);
            let d: u32 = parts[2].parse().unwrap_or(0);
            if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
                out.push(format!("invalid date `{}` on {}", t.date, t.payee));
            }
        }
    }
    if doc.txns.len() >= 4 {
        let mut mags: Vec<f64> = doc.txns.iter().map(|t| t.amount.abs()).collect();
        mags.sort_by(f64::total_cmp);
        let median = mags[mags.len() / 2];
        let mean = mags.iter().sum::<f64>() / (mags.len() as f64);
        let var = mags.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (mags.len() as f64);
        let stddev = var.sqrt();
        let threshold = (mean + 2.0 * stddev).max(median * 4.0);
        for t in &doc.txns {
            if t.amount.abs() > threshold && threshold > 0.0 && out.len() < 12 {
                out.push(format!(
                    "amount outlier {:+.2} {} ({} on {})",
                    t.amount, t.currency, t.payee, t.date
                ));
            }
        }
    }
    out.truncate(12);
    out
}

// ---------------------------------------------------------------------------
// Inspection & Audit Builder
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "aggregates cashflow, balances, IBAN/ABA checksums, PII, anomalies, and category summaries"
)]
pub(crate) fn build_finance_info(doc: &FinanceDoc) -> FinanceInfo {
    let mut total_inflow = 0.0;
    let mut total_outflow = 0.0;
    let mut unbalanced_count = 0usize;
    let mut duplicate_count = 0usize;
    let mut seen_keys = BTreeSet::new();
    let mut pii_findings = Vec::new();
    let mut validation_warnings = Vec::new();
    let mut cat_totals: BTreeMap<String, f64> = BTreeMap::new();
    let mut preview_txns = Vec::new();

    if let Some(acct) = &doc.account_id {
        if looks_like_sensitive_account_num(acct) {
            pii_findings.push(format!("account_id: {}", mask_identifier(acct)));
        }
        if looks_like_iban(acct) && !is_valid_iban_mod97(acct) {
            validation_warnings.push(format!("invalid IBAN MOD-97 checksum: {}", mask_identifier(acct)));
        }
    }
    if let Some(bank) = &doc.bank_id {
        if looks_like_sensitive_account_num(bank) {
            pii_findings.push(format!("bank_id: {}", mask_identifier(bank)));
        }
        if bank.len() == 9
            && bank.bytes().all(|b| b.is_ascii_digit())
            && !is_valid_aba_routing(bank)
        {
            validation_warnings.push(format!("invalid ABA routing checksum: {}", mask_identifier(bank)));
        }
    }

    for t in &doc.txns {
        if t.amount >= 0.0 {
            total_inflow += t.amount;
        } else {
            total_outflow += t.amount.abs();
        }
        if t.unbalanced {
            unbalanced_count += 1;
        }
        if !seen_keys.insert(txn_dedupe_key(t)) {
            duplicate_count += 1;
        }
        if looks_like_sensitive_account_num(&t.account) && pii_findings.len() < 16 {
            pii_findings.push(format!("txn.account: {}", mask_identifier(&t.account)));
        }
        if let Some(iban) = &t.counterparty_iban {
            if looks_like_sensitive_account_num(iban) && pii_findings.len() < 16 {
                pii_findings.push(format!("iban: {}", mask_identifier(iban)));
            }
            if looks_like_iban(iban)
                && !is_valid_iban_mod97(iban)
                && validation_warnings.len() < 16
            {
                validation_warnings.push(format!(
                    "invalid counterparty IBAN MOD-97: {}",
                    mask_identifier(iban)
                ));
            }
        }
        if let Some(rt) = &t.routing {
            if looks_like_sensitive_account_num(rt) && pii_findings.len() < 16 {
                pii_findings.push(format!("routing: {}", mask_identifier(rt)));
            }
            if rt.len() == 9
                && rt.bytes().all(|b| b.is_ascii_digit())
                && !is_valid_aba_routing(rt)
                && validation_warnings.len() < 16
            {
                validation_warnings.push(format!(
                    "invalid ABA routing checksum: {}",
                    mask_identifier(rt)
                ));
            }
        }
        if (text_contains_fin_pii(&t.payee) || text_contains_fin_pii(&t.memo))
            && pii_findings.len() < 16
        {
            pii_findings.push(format!("memo/payee PII on {}", t.date));
        }

        let cat_key = if t.category.is_empty() {
            "Uncategorized".to_owned()
        } else {
            t.category.clone()
        };
        *cat_totals.entry(cat_key).or_insert(0.0) += t.amount;

        if preview_txns.len() < 24 {
            preview_txns.push(FinanceTxnPreview {
                date: t.date.clone(),
                payee: truncate_str(&t.payee, 42),
                amount: round2(t.amount),
                currency: t.currency.clone(),
                category: t.category.clone(),
                balanced: !t.unbalanced,
            });
        }
    }

    let net_cashflow = round2(total_inflow - total_outflow);
    if let (Some(ob), Some(cb)) = (doc.opening_balance, doc.closing_balance)
        && ((ob + net_cashflow) - cb).abs() > 0.01
    {
        unbalanced_count += 1;
    }

    let anomalies = detect_anomalies(doc);

    let mut categories: Vec<(String, f64)> = cat_totals
        .into_iter()
        .map(|(k, v)| (k, round2(v)))
        .collect();
    categories.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    categories.truncate(12);

    FinanceInfo {
        fin_kind: doc.fin_kind.clone(),
        currency: doc.currency.clone(),
        transaction_count: doc.txns.len(),
        total_inflow: round2(total_inflow),
        total_outflow: round2(total_outflow),
        net_cashflow,
        opening_balance: doc.opening_balance.map(round2),
        closing_balance: doc.closing_balance.map(round2),
        unbalanced_count,
        duplicate_count,
        pii_findings,
        validation_warnings,
        anomalies,
        categories,
        preview_txns,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Formats + JSON, CSV, XLSX, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_finance(doc: &FinanceDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_finance_info(doc);
    match target {
        Format::Ofx => Ok(encode_ofx(doc, &info)),
        Format::Qif => Ok(encode_qif(doc)),
        Format::Mt940 => Ok(encode_mt940(doc, &info)),
        Format::Camt053 => Ok(encode_camt053(doc, &info)),
        Format::Pain001 => Ok(encode_pain001(doc)),
        Format::Nacha => Ok(encode_nacha(doc)),
        Format::Beancount => Ok(encode_beancount(doc)),
        Format::Ledger => Ok(encode_ledger(doc)),
        Format::Xbrl => Ok(encode_xbrl(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Xlsx => {
            let csv = encode_csv_report(doc);
            let res = crate::engines::data::process(Format::Csv, csv.as_bytes(), Format::Xlsx, &[], None)?;
            Ok(res.0)
        }
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_finance_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_finance_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: Format::Ofx.to_string(),
            to: target.to_string(),
        }),
    }
}

fn encode_ofx(doc: &FinanceDoc, info: &FinanceInfo) -> Vec<u8> {
    let acct = doc.account_id.as_deref().unwrap_or("****0000");
    let bank = doc.bank_id.as_deref().unwrap_or("****0000");
    let closing = info.closing_balance.unwrap_or(info.net_cashflow);
    let mut out = format!(
        "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\n\n<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n<STMTRS>\n<CURDEF>{}</CURDEF>\n<BANKACCTFROM>\n<BANKID>{}</BANKID>\n<ACCTID>{}</ACCTID>\n<ACCTTYPE>CHECKING</ACCTTYPE>\n</BANKACCTFROM>\n<BANKTRANLIST>\n",
        xml_escape(&doc.currency),
        xml_escape(bank),
        xml_escape(acct)
    );
    for (idx, t) in doc.txns.iter().enumerate() {
        let ttype = if t.amount >= 0.0 { "CREDIT" } else { "DEBIT" };
        let dt = t.date.replace('-', "");
        let fid = t
            .fitid
            .clone()
            .unwrap_or_else(|| format!("TXN-{:04}", idx + 1));
        let _ = writeln!(
            out,
            "<STMTTRN>\n<TRNTYPE>{ttype}</TRNTYPE>\n<DTPOSTED>{dt}</DTPOSTED>\n<TRNAMT>{:.2}</TRNAMT>\n<FITID>{}</FITID>\n<NAME>{}</NAME>\n<MEMO>{}</MEMO>\n</STMTTRN>",
            t.amount,
            xml_escape(&fid),
            xml_escape(&t.payee),
            xml_escape(&t.memo)
        );
    }
    let _ = writeln!(
        out,
        "</BANKTRANLIST>\n<LEDGERBAL>\n<BALAMT>{closing:.2}</BALAMT>\n<DTASOF>20261231</DTASOF>\n</LEDGERBAL>\n</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>"
    );
    out.into_bytes()
}

fn encode_qif(doc: &FinanceDoc) -> Vec<u8> {
    let mut out = String::from("!Type:Bank\n");
    for t in &doc.txns {
        let _ = writeln!(out, "D{}", t.date);
        let _ = writeln!(out, "T{:.2}", t.amount);
        let _ = writeln!(out, "P{}", t.payee.replace('\n', " "));
        if !t.memo.is_empty() {
            let _ = writeln!(out, "M{}", t.memo.replace('\n', " "));
        }
        if !t.category.is_empty() {
            let _ = writeln!(out, "L{}", t.category);
        }
        if let Some(fid) = &t.fitid {
            let _ = writeln!(out, "N{fid}");
        }
        out.push_str("^\n");
    }
    out.into_bytes()
}

fn encode_mt940(doc: &FinanceDoc, info: &FinanceInfo) -> Vec<u8> {
    let acct = doc.account_id.as_deref().unwrap_or("****0000");
    let open = info.opening_balance.unwrap_or(0.0);
    let close = info.closing_balance.unwrap_or(round2(open + info.net_cashflow));
    let open_dc = if open >= 0.0 { 'C' } else { 'D' };
    let close_dc = if close >= 0.0 { 'C' } else { 'D' };
    let mut out = format!(
        ":20:EXPORT2STMT\n:25:{acct}\n:28C:00001/001\n:60F:{open_dc}260101{}{}\n",
        doc.currency,
        format!("{:.2}", open.abs()).replace('.', ",")
    );
    for (idx, t) in doc.txns.iter().enumerate() {
        let yymmdd = iso_to_yymmdd(&t.date);
        let dc = if t.amount >= 0.0 { 'C' } else { 'D' };
        let amt = format!("{:.2}", t.amount.abs()).replace('.', ",");
        let fid = t
            .fitid
            .as_deref()
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("REF{:04}", idx + 1), str::to_owned);
        let _ = writeln!(out, ":61:{yymmdd}{dc}{amt}NTRF{fid}");
        let memo = if t.memo.is_empty() {
            t.category.as_str()
        } else {
            t.memo.as_str()
        };
        let _ = writeln!(out, ":86:{}/{}", t.payee.replace('/', " "), memo.replace('\n', " "));
    }
    let _ = writeln!(
        out,
        ":62F:{close_dc}261231{}{}",
        doc.currency,
        format!("{:.2}", close.abs()).replace('.', ",")
    );
    out.into_bytes()
}

fn encode_camt053(doc: &FinanceDoc, info: &FinanceInfo) -> Vec<u8> {
    let iban = doc.account_id.as_deref().unwrap_or("DE89****0000");
    let open = info.opening_balance.unwrap_or(0.0);
    let close = info.closing_balance.unwrap_or(round2(open + info.net_cashflow));
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\">\n  <BkToCstmrStmt>\n    <Stmt>\n      <Id>EXPORT2-STMT</Id>\n      <Acct><Id><IBAN>{}</IBAN></Id><Ccy>{}</Ccy></Acct>\n      <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"{}\">{:.2}</Amt><CdtDbtInd>{}</CdtDbtInd></Bal>\n      <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"{}\">{:.2}</Amt><CdtDbtInd>{}</CdtDbtInd></Bal>\n",
        xml_escape(iban),
        xml_escape(&doc.currency),
        xml_escape(&doc.currency),
        open.abs(),
        if open >= 0.0 { "CRDT" } else { "DBIT" },
        xml_escape(&doc.currency),
        close.abs(),
        if close >= 0.0 { "CRDT" } else { "DBIT" }
    );
    for (idx, t) in doc.txns.iter().enumerate() {
        let ind = if t.amount >= 0.0 { "CRDT" } else { "DBIT" };
        let fid = t
            .fitid
            .clone()
            .unwrap_or_else(|| format!("E2E-{:04}", idx + 1));
        let cp_block = t
            .counterparty_iban
            .as_deref()
            .map(|c| format!("<CdtrAcct><Id><IBAN>{}</IBAN></Id></CdtrAcct>", xml_escape(c)))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "      <Ntry>\n        <Amt Ccy=\"{}\">{:.2}</Amt>\n        <CdtDbtInd>{ind}</CdtDbtInd>\n        <BookgDt><Dt>{}</Dt></BookgDt>\n        <AcctSvcrRef>{}</AcctSvcrRef>\n        <NtryDtls><TxDtls><RltdPties><Cdtr><Nm>{}</Nm></Cdtr>{cp_block}</RltdPties><RmtInf><Ustrd>{}</Ustrd></RmtInf></TxDtls></NtryDtls>\n      </Ntry>",
            xml_escape(&t.currency),
            t.amount.abs(),
            xml_escape(&t.date),
            xml_escape(&fid),
            xml_escape(&t.payee),
            xml_escape(&t.memo)
        );
    }
    out.push_str("    </Stmt>\n  </BkToCstmrStmt>\n</Document>\n");
    out.into_bytes()
}

fn encode_pain001(doc: &FinanceDoc) -> Vec<u8> {
    let dbtr_iban = doc.account_id.as_deref().unwrap_or("DE89****0000");
    let ctrl_sum: f64 = doc.txns.iter().map(|t| t.amount.abs()).sum();
    let req_dt = doc
        .txns
        .first()
        .map_or("2026-01-15", |t| t.date.as_str());
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\">\n  <CstmrCdtTrfInitn>\n    <GrpHdr><MsgId>EXPORT2-PAIN001</MsgId><NbOfTxs>{}</NbOfTxs><CtrlSum>{ctrl_sum:.2}</CtrlSum></GrpHdr>\n    <PmtInf>\n      <PmtInfId>PMT-001</PmtInfId>\n      <ReqdExctnDt>{}</ReqdExctnDt>\n      <DbtrAcct><Id><IBAN>{}</IBAN></Id></DbtrAcct>\n",
        doc.txns.len(),
        xml_escape(req_dt),
        xml_escape(dbtr_iban)
    );
    for (idx, t) in doc.txns.iter().enumerate() {
        let fid = t
            .fitid
            .clone()
            .unwrap_or_else(|| format!("SEPA-{:04}", idx + 1));
        let cdtr_iban = t.counterparty_iban.as_deref().unwrap_or("FR76****0001");
        let _ = writeln!(
            out,
            "      <CdtTrfTxInf>\n        <PmtId><EndToEndId>{}</EndToEndId></PmtId>\n        <Amt><InstdAmt Ccy=\"{}\">{:.2}</InstdAmt></Amt>\n        <Cdtr><Nm>{}</Nm></Cdtr>\n        <CdtrAcct><Id><IBAN>{}</IBAN></Id></CdtrAcct>\n        <RmtInf><Ustrd>{}</Ustrd></RmtInf>\n      </CdtTrfTxInf>",
            xml_escape(&fid),
            xml_escape(&t.currency),
            t.amount.abs(),
            xml_escape(&t.payee),
            xml_escape(cdtr_iban),
            xml_escape(&t.memo)
        );
    }
    out.push_str("    </PmtInf>\n  </CstmrCdtTrfInitn>\n</Document>\n");
    out.into_bytes()
}

fn encode_nacha(doc: &FinanceDoc) -> Vec<u8> {
    let dest_rt = pad_left_trunc(doc.bank_id.as_deref().unwrap_or("****0000"), 9, ' ');
    let orig_id = "****00000";
    let eff_date = doc
        .txns
        .first()
        .map_or_else(|| "260115".to_owned(), |t| iso_to_yymmdd(&t.date));
    let mut lines = Vec::new();
    // Type 1: File Header (94 chars)
    lines.push(format!(
        "101 {dest_rt} {orig_id}2601151200A094101{:23}{:23}{:8}",
        pad_right_trunc("EXPORT2 BANK", 23),
        pad_right_trunc("EXPORT2 CORP", 23),
        ""
    ));
    // Type 5: Batch Header (94 chars)
    lines.push(format!(
        "5200{:16}{:20}{:10}PPD{:10}{eff_date}{eff_date}   1{:8}0000001",
        pad_right_trunc("EXPORT2 CORP", 16),
        "",
        pad_right_trunc("****000001", 10),
        pad_right_trunc("PAYMENT", 10),
        pad_right_trunc("****0000", 8)
    ));
    let mut total_debit_cents: u64 = 0;
    let mut total_credit_cents: u64 = 0;
    let mut entry_hash: u64 = 0;
    for (idx, t) in doc.txns.iter().enumerate() {
        let tc = if t.amount < 0.0 { "27" } else { "22" };
        let cents = ((t.amount.abs() * 100.0).round() as u64).min(9_999_999_999);
        if t.amount < 0.0 {
            total_debit_cents = total_debit_cents.saturating_add(cents);
        } else {
            total_credit_cents = total_credit_cents.saturating_add(cents);
        }
        let rt = pad_right_trunc(t.routing.as_deref().unwrap_or("****00000"), 9);
        let rt_prefix: String = rt.chars().take(8).collect();
        if let Ok(rt8) = rt_prefix.trim().parse::<u64>() {
            entry_hash = entry_hash.wrapping_add(rt8) % 10_000_000_000;
        }
        let acct = pad_right_trunc(&t.account, 17);
        let id_num = pad_right_trunc(t.fitid.as_deref().unwrap_or(""), 15);
        let name = pad_right_trunc(&t.payee, 22);
        let trace_clean = format!("EXPORT2{:08}", idx + 1);
        lines.push(format!(
            "6{tc}{rt}{acct}{cents:010}{id_num}{name}  0{trace_clean}"
        ));
    }
    let n = doc.txns.len();
    // Type 8: Batch Control (with exact NACHA 10-digit Entry Hash mod 10^10)
    lines.push(format!(
        "8200{n:06}{entry_hash:010}{total_debit_cents:012}{total_credit_cents:012}{:10}{:19}{:6}{:8}0000001",
        pad_right_trunc("****000001", 10),
        "",
        "",
        pad_right_trunc("****0000", 8)
    ));
    // Type 9: File Control
    lines.push(format!(
        "9000001000001{n:08}{entry_hash:010}{total_debit_cents:012}{total_credit_cents:012}{:39}",
        ""
    ));
    format!("{}\n", lines.join("\n")).into_bytes()
}

fn encode_beancount(doc: &FinanceDoc) -> Vec<u8> {
    let mut out = format!("option \"operating_currency\" \"{}\"\n\n", doc.currency);
    for t in &doc.txns {
        let acct = if t.account.contains(':') {
            t.account.clone()
        } else {
            format!("Assets:{}", sanitize_acct_seg(&t.account))
        };
        let cat = if t.category.contains(':') {
            t.category.clone()
        } else if t.amount >= 0.0 {
            "Income:General".to_owned()
        } else {
            "Expenses:General".to_owned()
        };
        let _ = writeln!(
            out,
            "{} * {} {}",
            t.date,
            json!(t.payee),
            json!(t.memo)
        );
        let _ = writeln!(out, "  {acct}  {:.2} {}", t.amount, t.currency);
        let offset = if t.unbalanced {
            round2(-t.amount + 1.0)
        } else {
            round2(-t.amount)
        };
        let _ = writeln!(out, "  {cat}  {offset:.2} {}\n", t.currency);
    }
    out.into_bytes()
}

fn encode_ledger(doc: &FinanceDoc) -> Vec<u8> {
    let mut out = String::new();
    for t in &doc.txns {
        let acct = if t.account.contains(':') {
            t.account.clone()
        } else {
            format!("Assets:{}", sanitize_acct_seg(&t.account))
        };
        let cat = if t.category.contains(':') {
            t.category.clone()
        } else if t.amount >= 0.0 {
            "Income:General".to_owned()
        } else {
            "Expenses:General".to_owned()
        };
        if t.memo.is_empty() {
            let _ = writeln!(out, "{} * {}", t.date, t.payee.replace(';', " "));
        } else {
            let _ = writeln!(
                out,
                "{} * {}  ; {}",
                t.date,
                t.payee.replace(';', " "),
                t.memo.replace('\n', " ")
            );
        }
        let _ = writeln!(out, "    {acct}    {:.2} {}", t.amount, t.currency);
        let offset = if t.unbalanced {
            round2(-t.amount + 1.0)
        } else {
            round2(-t.amount)
        };
        let _ = writeln!(out, "    {cat}    {offset:.2} {}\n", t.currency);
    }
    out.into_bytes()
}

fn encode_xbrl(doc: &FinanceDoc) -> Vec<u8> {
    let entity = doc.account_id.as_deref().unwrap_or("EXPORT2-ENTITY");
    let end_dt = doc
        .txns
        .last()
        .map_or("2026-12-31", |t| t.date.as_str());
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbrl xmlns=\"http://www.xbrl.org/2003/instance\" xmlns:iso4217=\"http://www.xbrl.org/2003/iso4217\" xmlns:us-gaap=\"http://fasb.org/us-gaap/2026\">\n  <context id=\"FY2026\"><entity><identifier scheme=\"http://www.sec.gov/CIK\">{}</identifier></entity><period><startDate>2026-01-01</startDate><endDate>{}</endDate></period></context>\n  <unit id=\"U1\"><measure>iso4217:{}</measure></unit>\n",
        xml_escape(entity),
        xml_escape(end_dt),
        xml_escape(&doc.currency)
    );
    for (idx, t) in doc.txns.iter().enumerate() {
        let tag = to_pascal_ident(&t.payee);
        let _ = writeln!(
            out,
            "  <us-gaap:{tag} id=\"fact-{}\" contextRef=\"FY2026\" unitRef=\"U1\" decimals=\"2\">{:.2}</us-gaap:{tag}>",
            idx + 1,
            t.amount
        );
    }
    out.push_str("</xbrl>\n");
    out.into_bytes()
}

fn encode_json_report(doc: &FinanceDoc, info: &FinanceInfo) -> String {
    let rows: Vec<JsonValue> = doc
        .txns
        .iter()
        .map(|t| {
            json!({
                "date": t.date,
                "payee": t.payee,
                "amount": round2(t.amount),
                "currency": t.currency,
                "category": t.category,
                "account": t.account,
                "memo": t.memo,
                "balanced": !t.unbalanced,
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "title": doc.title,
        "summary": info,
        "transactions": rows,
    }))
    .unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &FinanceDoc) -> String {
    let mut out = String::from("date,payee,amount,currency,category,account,memo\n");
    for t in &doc.txns {
        let _ = writeln!(
            out,
            "{},{},{:.2},{},{},{},{}",
            csv_cell(&t.date),
            csv_cell(&t.payee),
            t.amount,
            csv_cell(&t.currency),
            csv_cell(&t.category),
            csv_cell(&t.account),
            csv_cell(&t.memo)
        );
    }
    out
}

fn encode_markdown_report(doc: &FinanceDoc, info: &FinanceInfo) -> String {
    let mut out = format!("# {}\n\n", doc.title);
    let _ = writeln!(
        out,
        "- **Kind:** `{}` | **Currency:** `{}` | **Txns:** {} | **Inflow:** +{:.2} | **Outflow:** -{:.2} | **Net:** {:.2} | **PII:** {} | **Unbalanced:** {}\n",
        info.fin_kind,
        info.currency,
        info.transaction_count,
        info.total_inflow,
        info.total_outflow,
        info.net_cashflow,
        info.pii_findings.len(),
        info.unbalanced_count
    );
    out.push_str("| Date | Payee | Category | Amount | Status |\n| :--- | :--- | :--- | ---: | :--- |\n");
    for p in &info.preview_txns {
        let _ = writeln!(
            out,
            "| `{}` | {} | `{}` | {:+.2} {} | {} |",
            p.date,
            p.payee.replace('|', "\\|"),
            p.category,
            p.amount,
            p.currency,
            if p.balanced { "OK" } else { "UNBALANCED" }
        );
    }
    out
}

fn encode_html_report(doc: &FinanceDoc, info: &FinanceInfo) -> String {
    let svg = render_finance_svg(doc, info);
    let mut rows = String::new();
    for p in &info.preview_txns {
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td><code>{}</code></td><td style=\"text-align:right\">{:+.2} {}</td></tr>",
            xml_escape(&p.date),
            xml_escape(&p.payee),
            xml_escape(&p.category),
            p.amount,
            xml_escape(&p.currency)
        );
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;margin:24px}}\
table{{width:100%;border-collapse:collapse;margin-top:16px}}th,td{{border-bottom:1px solid #1e293b;padding:8px;text-align:left;font-size:13px}}\
code{{color:#38bdf8}}</style></head><body>{svg}<table><thead><tr><th>Date</th><th>Payee</th><th>Category</th><th style=\"text-align:right\">Amount</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        xml_escape(&doc.title)
    )
}

// ---------------------------------------------------------------------------
// Dark-Slate Cashflow, Category & Reconciliation SVG Renderer
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "SVG cashflow, category breakdown, and financial audit dashboard renderer"
)]
pub(crate) fn render_finance_svg(doc: &FinanceDoc, info: &FinanceInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let badge = format!("{} | {}", info.fin_kind.to_uppercase(), info.currency);
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"142\" height=\"26\" rx=\"6\" fill=\"#10b981\" fill-opacity=\"0.20\" stroke=\"#34d399\" stroke-width=\"1\"/>\
<text x=\"95\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"#a7f3d0\">{}</text>",
        xml_escape(&badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"180\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(&doc.title, 38))
    );

    let sub = format!(
        "{} txns | inflow +{:.2} | outflow -{:.2} | net {:+.2} {} | pii {} | dupes {}",
        info.transaction_count,
        info.total_inflow,
        info.total_outflow,
        info.net_cashflow,
        info.currency,
        info.pii_findings.len(),
        info.duplicate_count
    );
    let _ = writeln!(
        svg,
        "<text id=\"fin-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    let (pill_col, pill_txt, pill_lbl) = if !info.pii_findings.is_empty() {
        ("#ef4444", "#fca5a5", format!("{} PII EXPOSED", info.pii_findings.len()))
    } else if info.unbalanced_count > 0 || info.duplicate_count > 0 {
        ("#f59e0b", "#fcd34d", "RECONCILE NEEDED".to_owned())
    } else {
        ("#10b981", "#6ee7b7", "RECONCILED OK".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"764\" y=\"20\" width=\"172\" height=\"26\" rx=\"6\" fill=\"{pill_col}\" fill-opacity=\"0.16\" stroke=\"{pill_col}\" stroke-width=\"1\"/>\
<text x=\"850\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_txt}\">{}</text>",
        xml_escape(&pill_lbl)
    );

    svg.push_str("<g id=\"fin-chart\">");
    // Left top panel: Ledger / Transactions list (up to 7 rows)
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"572\" height=\"294\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">TRANSACTIONS &amp; LEDGER ENTRIES</text>");

    for (idx, p) in info.preview_txns.iter().take(7).enumerate() {
        let y = 116.0 + (idx as f64) * 36.0;
        let accent = if !p.balanced {
            "#f59e0b"
        } else if p.amount >= 0.0 {
            "#34d399"
        } else {
            "#f87171"
        };
        let _ = writeln!(
            svg,
            "<rect x=\"38\" y=\"{y:.1}\" width=\"544\" height=\"29\" rx=\"6\" fill=\"#1e293b\" fill-opacity=\"0.55\" stroke=\"{accent}\" stroke-opacity=\"0.4\" stroke-width=\"1\"/>\
<rect x=\"38\" y=\"{y:.1}\" width=\"4\" height=\"29\" rx=\"2\" fill=\"{accent}\"/>\
<text x=\"50\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>\
<text x=\"134\" y=\"{:.1}\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11.5\" font-weight=\"600\" fill=\"#f8fafc\">{}</text>\
<text x=\"360\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#64748b\">{}</text>\
<text x=\"570\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{accent}\">{:+.2}</text>",
            y + 18.5,
            xml_escape(&p.date),
            y + 18.5,
            xml_escape(&truncate_str(&p.payee, 24)),
            y + 18.5,
            xml_escape(&truncate_str(&p.category, 18)),
            y + 18.5,
            p.amount
        );
    }

    // Left bottom panel: Running Balance Sparkline Curve
    svg.push_str("<g id=\"fin-balance-curve\">");
    svg.push_str("<rect x=\"24\" y=\"386\" width=\"572\" height=\"120\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"40\" y=\"406\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"10.5\" font-weight=\"600\" fill=\"#38bdf8\">RUNNING BALANCE TRAJECTORY</text>");
    let mut curve_pts = Vec::with_capacity(doc.txns.len() + 1);
    let mut running = info.opening_balance.unwrap_or(0.0);
    curve_pts.push(running);
    for t in doc.txns.iter().take(64) {
        running = round2(running + t.amount);
        curve_pts.push(running);
    }
    let min_v = curve_pts.iter().copied().fold(f64::INFINITY, f64::min);
    let max_v = curve_pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max_v - min_v).max(1.0);
    let n_pts = curve_pts.len().max(2);
    let mut poly = String::new();
    for (i, v) in curve_pts.iter().enumerate() {
        let x = 44.0 + (i as f64) / ((n_pts - 1) as f64) * 532.0;
        let y = 488.0 - ((*v - min_v) / span) * 66.0;
        let _ = write!(poly, "{x:.1},{y:.1} ");
    }
    let _ = writeln!(
        svg,
        "<polyline points=\"{}\" fill=\"none\" stroke=\"#34d399\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
<text x=\"580\" y=\"406\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#94a3b8\">MIN {:.2} | MAX {:.2} {}</text>",
        poly.trim(),
        min_v,
        max_v,
        xml_escape(&info.currency)
    );
    svg.push_str("</g>");

    // Right panel: Category Cashflow Breakdown Bars
    svg.push_str("<rect x=\"612\" y=\"82\" width=\"324\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"628\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">CATEGORY CASHFLOW BREAKDOWN</text>");
    let max_cat = info
        .categories
        .iter()
        .map(|(_, v)| v.abs())
        .fold(1.0_f64, f64::max);
    for (idx, (cat, val)) in info.categories.iter().take(8).enumerate() {
        let y = 122.0 + (idx as f64) * 44.0;
        let bar_w = ((val.abs() / max_cat) * 288.0).clamp(8.0, 288.0);
        let col = if *val >= 0.0 { "#10b981" } else { "#6366f1" };
        let _ = writeln!(
            svg,
            "<text x=\"628\" y=\"{y:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#e2e8f0\">{}</text>\
<text x=\"916\" y=\"{y:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" font-weight=\"700\" fill=\"{col}\">{:+.2}</text>\
<rect x=\"628\" y=\"{:.1}\" width=\"288\" height=\"10\" rx=\"4\" fill=\"#1e293b\"/>\
<rect x=\"628\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"10\" rx=\"4\" fill=\"{col}\"/>",
            xml_escape(&truncate_str(cat, 22)),
            val,
            y + 7.0,
            y + 7.0
        );
    }
    svg.push_str("</g>");

    svg.push_str("<g id=\"fin-audit-bar\">");
    let bal_str = match (info.opening_balance, info.closing_balance) {
        (Some(ob), Some(cb)) => format!("OPEN {ob:.2} -> CLOSE {cb:.2} {}", info.currency),
        _ => format!("NET {:+.2} {}", info.net_cashflow, info.currency),
    };
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">{}</text>",
        xml_escape(&bal_str)
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">PII {} | UNBALANCED {} | DUPES {}</text>",
        info.pii_findings.len(),
        info.unbalanced_count,
        info.duplicate_count
    );
    svg.push_str("</g></svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn parse_amount(raw: &str) -> Option<f64> {
    let s = raw.trim().replace(['$', '€', '£', ' '], "");
    if s.is_empty() {
        return None;
    }
    // Support European decimal comma (`1234,56`) vs US thousands comma (`1,234.56`)
    let normalized = if s.contains(',') && !s.contains('.') {
        let after_last = s.rsplit_once(',').map_or("", |(_, r)| r);
        if after_last.len() <= 2 {
            s.replace(',', ".")
        } else {
            s.replace(',', "")
        }
    } else {
        s.replace(',', "")
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn looks_like_iso_date_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[0..4].iter().all(u8::is_ascii_digit)
        && (b[4] == b'-' || b[4] == b'/')
        && b[5..7].iter().all(u8::is_ascii_digit)
        && (b[7] == b'-' || b[7] == b'/')
        && b[8..10].iter().all(u8::is_ascii_digit)
}

fn normalize_date(raw: &str) -> String {
    let t = raw.trim();
    if looks_like_iso_date_prefix(t) {
        return format!("{}-{}-{}", &t[0..4], &t[5..7], &t[8..10]);
    }
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() >= 8 {
        return format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8]);
    }
    if digits.len() == 6 {
        return format!("20{}-{}-{}", &digits[0..2], &digits[2..4], &digits[4..6]);
    }
    // MM/DD/YYYY or MM/DD'YY (QIF)
    let parts: Vec<&str> = t.split(['/', '-', '\'']).collect();
    if parts.len() == 3 {
        let p0 = parts[0].trim();
        let p1 = parts[1].trim();
        let p2 = parts[2].trim();
        if p0.len() == 4 {
            return format!("{p0}-{p1:0>2}-{p2:0>2}");
        }
        let yr = if p2.len() == 2 {
            format!("20{p2}")
        } else {
            p2.to_owned()
        };
        if yr.len() == 4 {
            return format!("{yr}-{p0:0>2}-{p1:0>2}");
        }
    }
    "2026-01-01".to_owned()
}

fn iso_to_yymmdd(date: &str) -> String {
    let digits: String = date.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 8 {
        digits[2..8].to_owned()
    } else if digits.len() == 6 {
        digits
    } else {
        "260101".to_owned()
    }
}

fn extract_tag_value(text: &str, tag: &str) -> Option<String> {
    let needle = format!("<{tag}>");
    let pos = text.find(&needle)?;
    let rest = &text[pos + needle.len()..];
    let end = rest.find(['<', '\n', '\r']).unwrap_or(rest.len());
    let val = rest[..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(xml_unescape(val))
    }
}

fn split_tag_blocks<'a>(text: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find(&open) {
        let after = &rest[pos + open.len()..];
        let end = after
            .find(&close)
            .or_else(|| after.find(&open))
            .unwrap_or(after.len());
        out.push(&after[..end]);
        rest = &after[end..];
    }
    out
}

fn extract_xml_tag(text: &str, tag: &str) -> Option<String> {
    let open_exact = format!("<{tag}>");
    let open_attr = format!("<{tag} ");
    let start_pos = text
        .find(&open_exact)
        .map(|p| (p, p + open_exact.len()))
        .or_else(|| {
            let p = text.find(&open_attr)?;
            let gt = text[p..].find('>')?;
            Some((p, p + gt + 1))
        })?;
    let rest = &text[start_pos.1..];
    let close = format!("</{tag}>");
    let end = rest.find(&close)?;
    let val = rest[..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(xml_unescape(val))
    }
}

fn extract_xml_attr(text: &str, tag: &str, attr: &str) -> Option<String> {
    let open_attr = format!("<{tag} ");
    let p = text.find(&open_attr)?;
    let gt = text[p..].find('>')?;
    let header = &text[p..p + gt];
    let pat = format!("{attr}=\"");
    let a = header.find(&pat)?;
    let rest = &header[a + pat.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn split_xml_blocks<'a>(text: &'a str, tag: &str) -> Vec<&'a str> {
    let open_a = format!("<{tag}>");
    let open_b = format!("<{tag} ");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find(&open_a).or_else(|| rest.find(&open_b)) {
        let after = &rest[pos..];
        let Some(end) = after.find(&close) else {
            break;
        };
        out.push(&after[..end + close.len()]);
        rest = &after[end + close.len()..];
    }
    out
}

fn pad_right_trunc(s: &str, width: usize) -> String {
    let mut out: String = s
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .take(width)
        .collect();
    while out.len() < width {
        out.push(' ');
    }
    out
}

fn pad_left_trunc(s: &str, width: usize, ch: char) -> String {
    let trimmed: String = s
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .take(width)
        .collect();
    let pad = width.saturating_sub(trimmed.len());
    let mut out = String::with_capacity(width);
    for _ in 0..pad {
        out.push(ch);
    }
    out.push_str(&trimmed);
    out
}

fn sanitize_acct_seg(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(20)
        .collect();
    if cleaned.is_empty() {
        "Checking".to_owned()
    } else {
        cleaned
    }
}

fn to_pascal_ident(s: &str) -> String {
    let mut out = String::new();
    for part in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        format!("Fact{out}")
    } else {
        out
    }
}

fn sanitize_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(36)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "item".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n'], " "))
    } else {
        s.to_owned()
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}
