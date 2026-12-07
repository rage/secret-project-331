use crate::domain::oauth::errors::OAuthError;

pub trait OAuthValidate: Sized {
    type Output;
    fn validate(&self) -> Result<Self::Output, OAuthError>;
}
