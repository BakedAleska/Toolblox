import type { EditionId } from "./types";

/** Whether the app has the account manager. The Vite mode is a build-time constant, and this is its
 * own constant rather than only a field of `edition`, so the bundler can drop the screens behind it
 * from the Sparrow build. */
export const hasAccounts = import.meta.env.MODE !== "sparrow";

const assets = `${import.meta.env.BASE_URL}assets`;

/** The app this build is, from the Vite mode. */
export const edition: { id: EditionId; name: string; logo: string; accounts: boolean } = import.meta.env.MODE === "sparrow"
  ? { id: "sparrow", name: "Toolblox Sparrow", logo: `${assets}/logo-sparrow.svg`, accounts: hasAccounts }
  : import.meta.env.MODE === "canary"
    ? { id: "canary", name: "Toolblox Canary", logo: `${assets}/logo-canary.svg`, accounts: hasAccounts }
    : { id: "toolblox", name: "Toolblox", logo: `${assets}/logo.svg`, accounts: hasAccounts };

/** The title of the first page. */
export const homeTitle = hasAccounts ? "Dashboard" : "Home";
