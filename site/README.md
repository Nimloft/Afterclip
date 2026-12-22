# afterclip.app

The website: one page, `index.html`, with its pictures in `assets/`.

Run from the repository root with Node.js 20 or newer.

- `node site/build.mjs` assembles the static site in `site/dist/` from `index.html`, `404.html`, `assets/`, `_headers`, `_redirects`, `_routes.json` and `LICENSE`. The Inter font in `assets/fonts/` is served from the site itself, under the licence beside it.
- `node site/build.mjs --serve` also serves it at http://127.0.0.1:8100/.

The version badge is filled in by the visitor's browser, never by the build, so an old deployment can't show an old version. On Cloudflare Pages, the site's `/release` function reads GitHub's published updater manifest and caches it for two minutes. If GitHub doesn't answer, it uses nimloft.com's release list, then the last release it saw.

The privacy policy for the site and the app is https://nimloft.com/privacy. `/privacy` redirects to it.

## Deploying

The Cloudflare Pages project `afterclip` publishes changes to `site/*` or `LICENSE` on `Nimloft/Afterclip`'s `main` branch. Matching changes on other branches get preview deployments. The project's own address is `afterclip-6nr.pages.dev`, which search engines are told not to index. `afterclip.pages.dev` belongs to someone else.

If a website push is missing from Deployments after a repository transfer, check both sides of the connection.

1. In [Nimloft’s GitHub app settings](https://github.com/organizations/Nimloft/settings/installations), open **Cloudflare Workers & Pages → Configure**. Check that the selected repositories include `Nimloft/Afterclip`.
2. In Cloudflare Pages, check the repository owner in **Settings → Build → Git repository**. If it still names the previous owner, [reconnect the existing project](https://developers.cloudflare.com/pages/configuration/git-integration/troubleshooting/#reconnect-a-github-repository).
3. After the next website push, run `npx wrangler pages deployment list --project-name afterclip --environment production`. Check the source commit against `git rev-parse --short HEAD` and confirm the deployment succeeded.

Set up once, in the Cloudflare dashboard under **Workers & Pages → Create → Pages → Connect to Git**:

| Setting | Value |
| --- | --- |
| Repository | `Nimloft/Afterclip`, production branch `main` |
| Framework preset | None |
| Root directory | `site` |
| Build command | `node build.mjs` |
| Build output directory | `dist` |
| Build watch paths (Settings → Builds) | include `site/*` and `LICENSE`, so app-only commits don't rebuild the site |

Then **Custom domains → Set up a custom domain → afterclip.app** (and `www.afterclip.app` if you use it). Cloudflare replaces the domain's DNS record for the old web host. `.node-version` picks Node 22, and `_headers` sets the response headers. `/api/*` on the same domain stays with the user-count [usage Worker](../server/usage/README.md), deployed separately with Wrangler; Worker routes take priority over Pages, so the usage ping and stats dashboard keep working.

Keep the site in step with the README when features change.
