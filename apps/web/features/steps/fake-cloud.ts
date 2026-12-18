// Google Drive and Dropbox for the sync feature, with no real accounts. The app calls the real
// provider hosts (src/sync/oauth.ts, src/sync/providers/); each browser context routes those
// hosts to the local fakes (fixtures.ts), so the app code is the same as in production.

import type { Route } from "@playwright/test";
import { FakeDrive } from "./fake-drive";
import { FakeDropbox } from "./fake-dropbox";
import { FakeOAuth } from "./fake-oauth";

/** The hosts that the app calls for Google Drive and Dropbox. */
export const CLOUD_HOSTS =
  /^https:\/\/(accounts\.google\.com|oauth2\.googleapis\.com|www\.googleapis\.com|www\.dropbox\.com|api\.dropboxapi\.com|content\.dropboxapi\.com)\//;

export class FakeCloud {
  readonly googleOAuth = new FakeOAuth();
  readonly drive = new FakeDrive(this.googleOAuth);
  readonly dropboxOAuth = new FakeOAuth();
  readonly dropbox = new FakeDropbox(this.dropboxOAuth);

  async start(): Promise<void> {
    await Promise.all([
      this.googleOAuth.start(),
      this.drive.start(),
      this.dropboxOAuth.start(),
      this.dropbox.start(),
    ]);
  }

  async stop(): Promise<void> {
    await Promise.all([
      this.googleOAuth.stop(),
      this.drive.stop(),
      this.dropboxOAuth.stop(),
      this.dropbox.stop(),
    ]);
  }

  /** The local URL for a request to a provider host, or undefined for an unknown endpoint. */
  private target(url: URL): string | undefined {
    const path = `${url.pathname}${url.search}`;
    switch (`${url.host}${url.pathname}`) {
      case "accounts.google.com/o/oauth2/v2/auth":
        return this.googleOAuth.authorizeUrl(url);
      case "oauth2.googleapis.com/token":
        return this.googleOAuth.tokenUrl();
      case "oauth2.googleapis.com/revoke":
        return this.googleOAuth.revokeUrl();
      case "www.dropbox.com/oauth2/authorize":
        return this.dropboxOAuth.authorizeUrl(url);
      case "api.dropboxapi.com/oauth2/token":
        return this.dropboxOAuth.tokenUrl();
    }
    if (url.host === "www.googleapis.com") return `${this.drive.origin}${path}`;
    if (url.host === "api.dropboxapi.com") return `${this.dropbox.origin}/api${path}`;
    if (url.host === "content.dropboxapi.com") return `${this.dropbox.origin}/content${path}`;
    return undefined;
  }

  /** Answers a routed request from the fakes; redirects go back to the browser. */
  async forward(route: Route): Promise<void> {
    const target = this.target(new URL(route.request().url()));
    if (target === undefined) {
      await route.fulfill({ status: 404, body: "not faked" });
      return;
    }
    const response = await route.fetch({ url: target, maxRedirects: 0 });
    await route.fulfill({ response });
  }
}
