// The sign-in server of one cloud provider for the sync feature: oauth2-mock-server in this
// process. It checks PKCE (S256) and issues tokens for the authorization_code and
// refresh_token grants. The fake file APIs (fake-drive.ts, fake-dropbox.ts) accept only the
// access tokens that it issued and did not expire.

import { createHash, randomBytes } from "node:crypto";
import { Events, OAuth2Server, type MutableResponse } from "oauth2-mock-server";
import type { TokenRequestIncomingMessage } from "oauth2-mock-server";

/** What the sign-in page does with the next authorization request. */
export type Consent =
  /** Gives a code for the request, with its state. */
  | "grant"
  /** Gives a code, but with the state of another request. */
  | "otherState"
  /** Gives a code that belongs to another PKCE challenge. */
  | "otherChallenge";

export class FakeOAuth {
  private readonly server = new OAuth2Server();
  /** Access tokens that the file API accepts. */
  private readonly accessTokens = new Set<string>();
  /** Refresh token to the client id that it was issued to. */
  private readonly refreshTokens = new Map<string, string>();
  /** The grant type of every token request that got tokens, in order. */
  readonly grants: string[] = [];
  /** Token requests that were refused. */
  refusals = 0;
  consent: Consent = "grant";

  async start(): Promise<void> {
    await this.server.issuer.keys.generate("RS256");
    this.server.service.on(Events.BeforeResponse, (response, req) => {
      this.answer(response, req);
    });
    await this.server.start(0, "127.0.0.1");
  }

  async stop(): Promise<void> {
    await this.server.stop();
  }

  private get origin(): string {
    return `http://127.0.0.1:${this.server.address().port}`;
  }

  /**
   * The local authorize URL for the app's authorization request. The mock server redirects to
   * the app's redirect URI with a code and the request's state.
   */
  authorizeUrl(request: URL): string {
    const url = new URL("/authorize", this.origin);
    url.search = request.search;
    if (this.consent === "otherChallenge") {
      const verifier = randomBytes(32).toString("base64url");
      url.searchParams.set(
        "code_challenge",
        createHash("sha256").update(verifier).digest("base64url"),
      );
    }
    if (this.consent === "otherState") {
      url.searchParams.set("state", randomBytes(16).toString("base64url"));
    }
    return url.href;
  }

  tokenUrl(): string {
    return new URL("/token", this.origin).href;
  }

  revokeUrl(): string {
    return new URL("/revoke", this.origin).href;
  }

  /** True when `authorization` is "Bearer <token>" with a token that is valid now. */
  accepts(authorization: string | undefined): boolean {
    const match = /^Bearer (\S+)$/.exec(authorization ?? "");
    return match !== null && this.accessTokens.has(match[1]!);
  }

  /** Every access token expires now; the refresh tokens stay valid. */
  expireAccessTokens(): void {
    this.accessTokens.clear();
  }

  revoke(token: string): void {
    this.accessTokens.delete(token);
    this.refreshTokens.delete(token);
  }

  /** Records the issued tokens; refuses a refresh token that this server did not issue. */
  private answer(response: MutableResponse, req: TokenRequestIncomingMessage): void {
    const body = req.body as unknown as Record<string, unknown>;
    const clientId = typeof body.client_id === "string" ? body.client_id : "";
    if (body.grant_type === "refresh_token") {
      const owner = this.refreshTokens.get(String(body.refresh_token));
      if (owner === undefined || owner !== clientId) {
        this.refusals++;
        response.statusCode = 400;
        response.body = { error: "invalid_grant" };
        return;
      }
    }
    if (response.statusCode !== 200 || typeof response.body !== "object") return;
    const { access_token: access, refresh_token: refresh } = response.body;
    if (typeof access === "string") this.accessTokens.add(access);
    if (typeof refresh === "string") this.refreshTokens.set(refresh, clientId);
    this.grants.push(String(body.grant_type));
  }
}
