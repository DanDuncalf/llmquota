//! Prepaid balance providers: Novita and Hyperbolic.
//! Port of src/scraper/providers/{novita,hyperbolic}.ts.

use crate::base::{account_model_suffix, key_account_name, keyed_accounts, metered_bucket, round_money, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::util::describe_http_failure;
use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use serde_json::Value;

fn fail(ctx: &Ctx, id: &str, provider: &str, display: &str, label: &str, reason: &str, account: Option<&str>) -> Bucket {
    Spec { account: account.map(str::to_string), ..Spec::new(id, provider, display, Some(label), "metered") }.unavailable(ctx, reason)
}

async fn get_meta(ctx: &Ctx, url: &str, key: &str) -> Result<Value, Error> {
    let req = Request::get(url).header("Authorization", format!("Bearer {key}")).header("Accept", "application/json").manual();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

pub async fn novita(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "NOVITA_API_KEY");
    let f = |id: String, r: &str, a: Option<&str>| fail(ctx, &id, "novita", "Novita AI", "Balance", r, a);
    if accounts.is_empty() {
        return Ok(vec![f("novita-balance".into(), "set NOVITA_API_KEY (novita.ai console → API Keys)", None)]);
    }
    let usd = |v: Option<&Value>| strict_number(v.unwrap_or(&Value::Null)).map(|n| round_money(n / 10_000.0, 4));
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let id = format!("novita-balance{}", account_model_suffix(acct, accounts.len()));
        match get_meta(ctx, "https://api.novita.ai/openapi/v1/billing/balance/detail", &acct.key).await {
            Err(e) => out.push(f(id, &describe_http_failure("Novita", &e), account.as_deref())),
            Ok(data) => match usd(data.get("availableBalance")) {
                None => out.push(f(id, "Novita response had no valid availableBalance (shape changed)", account.as_deref())),
                Some(a) if a <= 0.0 => out.push(f(id, &format!("Novita balance is ${} — top up to use it as backup", to_fixed(a, 2)), account.as_deref())),
                Some(a) => {
                    let (cash, credit) = (usd(data.get("cashBalance")), usd(data.get("creditLimit")));
                    let notes = match (cash, credit) {
                        (Some(c), Some(l)) => format!("${} available (${} cash + ${} credit limit)", to_fixed(a, 2), to_fixed(c, 2), to_fixed(l, 2)),
                        _ => format!("${} available", to_fixed(a, 2)),
                    };
                    out.push(metered_bucket(
                        ctx,
                        &Row {
                            provider: "novita".into(),
                            model_id: id,
                            display_name: "Novita AI".into(),
                            window_label: "Balance".into(),
                            account: account.clone(),
                            balance_usd: Some(a),
                            backup_enabled: Some(true),
                            limit_label: Some("Prepaid credits".into()),
                            notes: Some(notes),
                            ..Default::default()
                        },
                    ));
                }
            },
        }
    }
    Ok(out)
}

pub async fn hyperbolic(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "HYPERBOLIC_API_KEY");
    let f = |id: String, r: &str, a: Option<&str>| fail(ctx, &id, "hyperbolic", "Hyperbolic", "Credits", r, a);
    if accounts.is_empty() {
        return Ok(vec![f("hyperbolic-balance".into(), "set HYPERBOLIC_API_KEY (app.hyperbolic.xyz → Settings → API Key)", None)]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let id = format!("hyperbolic-balance{}", account_model_suffix(acct, accounts.len()));
        match get_meta(ctx, "https://api.hyperbolic.xyz/billing/get_current_balance", &acct.key).await {
            Err(e) => out.push(f(id, &describe_http_failure("Hyperbolic", &e), account.as_deref())),
            Ok(data) => match strict_number(data.get("credits").unwrap_or(&Value::Null)) {
                None => out.push(f(id, "Hyperbolic response had no valid credits field (shape changed)", account.as_deref())),
                Some(c) if c <= 0.0 => out.push(f(id, &format!("Hyperbolic balance is {} credits — top up to use it as backup", number(round_money(c, 2))), account.as_deref())),
                Some(c) => out.push(metered_bucket(
                    ctx,
                    &Row {
                        provider: "hyperbolic".into(),
                        model_id: id,
                        display_name: "Hyperbolic".into(),
                        window_label: "Credits".into(),
                        account: account.clone(),
                        balance_credits: Some(c),
                        backup_enabled: Some(true),
                        limit_label: Some("Prepaid credits".into()),
                        notes: Some(format!("{} credits (units as reported by Hyperbolic, not converted to USD)", number(round_money(c, 2)))),
                        ..Default::default()
                    },
                )),
            },
        }
    }
    Ok(out)
}
