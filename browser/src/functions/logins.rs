//! `browser::logins::find` and `browser::logins::fill`: the sign-in picker.
//! The person looking at a tab is offered the logins their password manager
//! has for the page, and picks one; the worker types it (`crate::logins`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindInput {
    pub session_id: String,
    /// The person asked to see the logins of a locked password manager: it
    /// may now ask them to unlock it, and the call waits for that.
    #[serde(default)]
    pub unlock: bool,
}

/// A place on the page, in viewport CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a login can fill, and what a form asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Username,
    Password,
    Code,
}

/// The account a login without a password is signed in with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SignInWith {
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Offer {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub parts: Vec<Part>,
    /// To show, not to fill: "Google, sam@example.com".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_in_with: Option<SignInWith>,
    /// Picking it types something here.
    pub fills: bool,
    /// Picking it presses the page's own button for this provider. With
    /// neither, it only tells the person which account they have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub press: Option<String>,
}

/// What the person does before a locked password manager shows its logins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Locked {
    /// The button that asks for it, such as "Show my logins".
    pub title: String,
    /// What it will ask of them, such as "Touch ID on your Mac".
    pub message: String,
}

/// Why no login can be offered, for a page that has a sign-in form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Unavailable {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct FindOutput {
    /// False: no `login_provider` is set, so there is nothing to ask again.
    pub provider: bool,
    /// The focused sign-in field; absent when nothing is to be offered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Names this form to `fill`; it ends with the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The site the logins are for, as Chromium names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    pub logins: Vec<Offer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<Unavailable>,
    /// The logins are to be had with `unlock`, when the person asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<Locked>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FillInput {
    pub session_id: String,
    /// The `form` of the `find` the person picked from.
    pub form: String,
    /// The picked login's id.
    pub login: String,
}

/// What the person has to do, when the sign-in could not be finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The page changed before anything was typed.
    PageChanged,
    /// The sign-in goes on at a site the login does not name.
    OtherSite,
    /// The form would send the login unprotected, or in the page's address.
    NotSecure,
    /// A captcha is waiting. What was typed is still in the form.
    Captcha,
    /// The site asks for a code the login does not hold.
    Code,
    /// The site asks for something the login does not hold.
    Missing,
    /// The site shows its form again: a wrong login, or something else to do.
    AskedAgain,
    /// The password manager did not give the login.
    Provider,
    /// The page took too long.
    TimedOut,
    /// Several sign-in forms, and none has the focus. Nothing was typed.
    SeveralForms,
    /// The form asks for more than a login holds. Nothing was typed.
    AsksMore,
    /// It is unclear which field is for the password. It was not typed.
    PasswordField,
    /// The page changed what was typed, or shows the password. Not sent.
    TypedChanged,
    /// The page's own button was pressed: the sign-in goes on with that
    /// other account.
    OtherAccount,
}

#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub struct FillOutput {
    /// The form was sent and is gone. Not proof of being signed in: the
    /// person sees the page.
    pub submitted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_person: Option<Why>,
    /// What was typed, in order.
    pub typed: Vec<Part>,
}
