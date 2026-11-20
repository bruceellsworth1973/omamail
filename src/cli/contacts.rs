use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default)]
struct AddressBook {
    entries: Vec<Value>,
    position_by_address: HashMap<String, usize>,
}

impl AddressBook {
    fn add_listing(&mut self, listing: &Value) {
        for contact in listing.as_array().into_iter().flatten() {
            let address = contact["email"].as_str().unwrap_or("").trim();
            if address.is_empty() {
                continue;
            }
            let name = contact["name"].as_str().unwrap_or("").trim();
            let entry = json!({"name": name, "address": address});
            match self.position_by_address.get(&address.to_lowercase()) {
                Some(&position) => {
                    if self.entries[position]["name"] == "" && !name.is_empty() {
                        self.entries[position] = entry;
                    }
                }
                None => {
                    self.position_by_address
                        .insert(address.to_lowercase(), self.entries.len());
                    self.entries.push(entry);
                }
            }
        }
    }
}

fn reported(operation: &str, code: &'static str) -> &'static str {
    eprintln!("omamail: {operation}: {code}");
    code
}

pub(super) async fn address_book(
    session: &crate::backend::Session,
) -> Result<Value, &'static str> {
    let mut book = AddressBook::default();
    let local = session
        .dispatch("contacts.suggest", &json!({}))
        .await
        .map_err(|code| reported("contacts.suggest", code))?;
    book.add_listing(&local);
    let registry = session
        .dispatch("accounts.list", &json!({}))
        .await
        .map_err(|code| reported("accounts.list", code))?;
    for account in registry["accounts"].as_array().into_iter().flatten() {
        if account["provider"] != "gmail" {
            continue;
        }
        let account_id = account["id"]
            .as_str()
            .ok_or_else(|| reported("accounts.list", "accounts_invalid"))?;
        let google = session
            .dispatch("contacts.google", &json!({"accountId": account_id}))
            .await
            .map_err(|code| reported(&format!("contacts.google {account_id}"), code))?;
        book.add_listing(&google["contacts"]);
    }
    Ok(Value::Array(book.entries))
}
