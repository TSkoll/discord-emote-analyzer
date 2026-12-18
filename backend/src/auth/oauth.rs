use reqwest::Client;
use url::Url;

use crate::config::AppConfig;
use crate::discord::DiscordError;
use crate::discord::models::{DiscordErrorBody, OAuthTokenResponse};

#[derive(Clone)]
pub struct OAuthClient {
    http: Client,
    authorize_url: String,
    token_url: String,
    revoke_url: String,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
}

impl OAuthClient {
    pub fn from_config(http: Client, config: &AppConfig) -> Result<Self, String> {
        let client_id = config
            .discord_client_id
            .clone()
            .ok_or_else(|| "DISCORD_CLIENT_ID is not configured".to_string())?;
        let client_secret = config
            .discord_client_secret
            .clone()
            .ok_or_else(|| "DISCORD_CLIENT_SECRET is not configured".to_string())?;
        Ok(Self {
            http,
            authorize_url: config.discord_oauth_authorize_url.clone(),
            token_url: config.discord_oauth_token_url.clone(),
            revoke_url: config.discord_oauth_revoke_url.clone(),
            client_id,
            client_secret,
            redirect_uri: config.discord_redirect_uri.clone(),
        })
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    pub fn authorization_url(
        &self,
        state: &str,
        code_challenge: &str,
    ) -> Result<String, DiscordError> {
        let mut url = Url::parse(&self.authorize_url)
            .map_err(|e| DiscordError::Transport(format!("invalid Discord authorize URL: {e}")))?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client_id)
            .append_pair("redirect_uri", &self.redirect_uri)
            .append_pair("scope", "identify guilds")
            .append_pair("state", state)
            .append_pair("code_challenge", code_challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(url.to_string())
    }

    pub async fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
    ) -> Result<OAuthTokenResponse, DiscordError> {
        let response = self
            .http
            .post(&self.token_url)
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("code_verifier", code_verifier),
            ])
            .send()
            .await
            .map_err(|e| DiscordError::Transport(e.to_string()))?;
        parse_token_response(response).await
    }

    pub async fn refresh_token(
        &self,
        refresh_token: &str,
    ) -> Result<OAuthTokenResponse, DiscordError> {
        let response = self
            .http
            .post(&self.token_url)
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ])
            .send()
            .await
            .map_err(|e| DiscordError::Transport(e.to_string()))?;
        parse_token_response(response).await
    }

    pub async fn revoke_token(&self, token: &str) -> Result<(), DiscordError> {
        let response = self
            .http
            .post(&self.revoke_url)
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(&[("token", token), ("token_type_hint", "access_token")])
            .send()
            .await
            .map_err(|e| DiscordError::Transport(e.to_string()))?;
        if response.status().is_success() {
            return Ok(());
        }
        Err(DiscordError::Api {
            status: response.status().as_u16(),
            code: None,
            message: "Discord rejected the token revocation".to_string(),
        })
    }
}

async fn parse_token_response(
    response: reqwest::Response,
) -> Result<OAuthTokenResponse, DiscordError> {
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| DiscordError::Transport(e.to_string()))?;
    if status.is_success() {
        serde_json::from_str::<OAuthTokenResponse>(&body)
            .map_err(|e| DiscordError::Decode(format!("invalid token response: {e}")))
    } else {
        let parsed: DiscordErrorBody = serde_json::from_str(&body).unwrap_or_default();
        Err(DiscordError::Api {
            status: status.as_u16(),
            code: parsed.code,
            message: parsed
                .message
                .unwrap_or_else(|| "OAuth token request failed".to_string()),
        })
    }
}

pub fn token_scopes(token: &OAuthTokenResponse) -> Vec<&str> {
    token
        .scope
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect()
}
