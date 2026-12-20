import { defineConfig } from 'vitepress'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

/*
A sidecar comes from this machine if it is staged here, and from production if it is not.

The production server answers one hostname out of two directories, falling through to downloads on a miss, which is how fuji.dmg and fuji.dmg.json sit at the apex beside the pages. Development has no second directory, and this plugin plus the proxy below are what stand in for that fallthrough — with a step in front that production does not need.

That first step is the point. `pnpm hash` stages packages and writes their sidecars into desktop/release and linux/release, and until they are uploaded the site has no way to show them: the page would say "not yet published" about a file sitting finished on your own disk. So this reads those two directories at request time and answers from them, and only calls through to the proxy for what this machine has not staged — the exe, say, which is built on the Windows box. Local work wins, production fills the gaps.

Read at request time and never copied. That matters, because copying is what the retired `pnpm fixtures` script did: it put this machine's sidecars in docs/public, where one left behind is baked into a build and shadows the real file on the server, pinning the download page to a stale hash that no other machine can see. A dev-only middleware cannot do that, because `vitepress build` never runs it.
*/
function stagedSidecars() {
	// from this file's own location rather than the working directory, the same rule scripts.js follows, because vitepress can be started from either the workspace or the root
	let staged = ['../../../desktop/release/', '../../../linux/release/'].map(where => fileURLToPath(new URL(where, import.meta.url)))
	return {
		name: 'fuji-staged-sidecars',
		configureServer(server) {
			// added here rather than in a returned function, so it runs before vite's own middlewares and gets first refusal ahead of the proxy
			server.middlewares.use((request, response, next) => {
				let asked = /^\/(fuji\.[a-z0-9_.]+\.json)(?:[?#]|$)/.exec(request.url || '')
				if (!asked) return next()
				for (let folder of staged) {
					let file = join(folder, asked[1])
					if (!existsSync(file)) continue
					response.setHeader('content-type', 'application/json')
					response.setHeader('x-fuji-sidecar', 'staged on this machine')// so a fetch can be told apart from the proxied one without guessing
					return response.end(readFileSync(file))
				}
				next()// nothing staged under that name, so the proxy asks production
			})
		},
	}
}

// Every extension tauri can bundle, so the client router treats these as files to fetch rather than
// pages to route to. Its own list happens to know exe and zip but not dmg, deb or appimage, and without
// this it resolves /fuji.dmg as a route and asks the server for fuji.dmg.html. Naming all of them,
// including the two it already knows, means this does not depend on what is on somebody else's list.
// Extensions we do not ship are here on purpose: nothing will ever be a page named .rpm, and listing
// one before the link exists is the only way a future download cannot arrive broken.
//
// Two things to know. Lowercase only — the lookup lowercases the extension it finds, but matches the
// list as written, so .AppImage is caught by appimage and never by AppImage. And this is set here
// rather than in an env file so that the site workspace keeps no .env of its own for vite to read.
process.env.VITE_EXTRA_EXTENSIONS = 'dmg,exe,msi,deb,rpm,appimage,sig,zip'

/*
The syntax colors. Shiki highlights every fence at build time using a real VS Code theme file, so this
is the same operation as changing a theme in an editor, by name, from the fifty-four Shiki bundles. The
colors end up inline on each token as --shiki-light and --shiki-dark custom properties, both palettes on
the page at once, which is why the appearance toggle never flashes — and why changing this needs a
rebuild rather than a stylesheet edit.

Each theme's own background is discarded: VitePress paints the block from --vp-code-block-bg, so a theme
has to read well on our near-white and near-black rather than on the cream or slate its author chose.
That is also why this is a pair and not one name.

Catppuccin was chosen by walking the alternatives. What it has is even chroma: the project is built as
one fixed set of accents held at a constant saturation and lightness across every hue, then assigned to
scopes, so no token shouts over its neighbours. Measured across seven token colors, mean saturation is
82% in latte and 78% in mocha against Solarized's 73%, and mocha's accents average 77% lightness where
fuji's own cyan is 81% — the same chroma with far more light behind it, which is what reads as neon.

It also italicizes comments, and that matters more than it looks: the two rules in theme/style.css that
carry a theme's fontStyle through to the page do nothing unless the theme asks for italic. Of the light
themes in the bundle only seven do, and no github-* variant is among them.

What was tried and set aside, in the order it was tried:

	github-light / github-dark             VitePress's default and the site's starting point; no italics
	solarized-light / solarized-dark       the runner-up. The only mode-symmetric pair — identical token
	                                       colors in both modes, only the comment grey moves — and the
	                                       only one putting fuji's hue on tokens you read constantly:
	                                       teal strings 14° from the cyan, blue functions 44°. Lost on
	                                       its keywords, a 100%-saturated olive 93° away, everywhere
	snazzy-light / monokai                 the loudest, and the reason the italics went missing
	material-theme-lighter / -ocean        cyan-forward but earthy and pastel
	one-light / one-dark-pro               crayon rather than permanent marker
	everforest-light / everforest-dark     earthy
	rose-pine-dawn / rose-pine             muted; three token scopes land on one colour

Further out, if the brief ever changes: light-plus and dark-plus are Visual Studio's primary palette,
keyword #0000ff, the crudest colors in the bundle and no italics anywhere. And markdown.theme takes a
theme object as readily as a name, so italics can be patched onto any of these — it needs @shikijs/themes
as a dependency of this workspace, since pnpm will not let us reach the copy inside vitepress.
*/
const markdown = {
	theme: {light: 'catppuccin-latte', dark: 'catppuccin-mocha'},
}

// Where the site actually lives. Said once here because three things need it and none of them should
// carry its own copy: the dev proxy below forwards to it, the download page prints it so a reader can
// copy or retype a full url, and that page's links point at it so they behave the same in development
// as in production. A relative link would work in production and 404 in development, and a link that
// read the browser's own origin would show localhost on a page whose job is to tell you where to get
// the file. This is the one value that moves if the site ever moves.
const origin = 'https://fujidesktop.app'

const description = 'A multimedia file manager designed with privacy and precision in mind'// the product sentence, the site's own description and the card's for any page without one of its own

// https://vitepress.dev/reference/site-config
export default defineConfig({
	markdown,

	title: 'Fuji',
	description,
	lastUpdated: true,// each page's foot shows the date of its last commit, read from git at build time, so the build has to run inside the checkout; the line itself is the theme's LastUpdated.vue, swapped in below
	sitemap: { hostname: origin },// sitemap.xml at the root of the built site, for a public site that wants to be found

	// cleanUrls stays off, which is vitepress's default: every link carries its .html, so every link
	// points at a file that exists and the site needs no rule on the server to resolve a bare path

	head: [
		// the cyan disc, the same mark as the application icon
		['link', { rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' }],

		// and nothing else. Every face the site sets text in is packaged with the repository and declared
		// in theme/style.css, so there is no stylesheet here to fetch from anybody. IBM Plex Mono used to
		// arrive as a google fonts link with preconnect hints to two of their hosts beside it; the files
		// are local now, which is what let all three lines go.
	],

	/*
	The download page fetches every sidecar at runtime, out of the downloads directory this hostname falls through to, so nothing here knows a hash and publishing a package changes the page without a rebuild.

	Development has no such directory. stagedSidecars above answers first from what is staged on this machine, and whatever it does not find reaches this proxy and comes from production. Both are dev only — vitepress build never runs configureServer or a dev proxy — which is the whole advantage over the copies that used to be dropped into docs/public: one of those left behind gets baked into a build and served from the site's own directory, shadowing the real file and pinning the page to a stale hash.
	*/
	vite: {
		plugins: [stagedSidecars()],
		// VitePress's "Last updated" line swapped for the theme's own LastUpdated.vue, which writes the date the way the download page does, 2026 October 11, in place of Intl's reader-locale form. An alias on the internal component's path is how VitePress says to override one of its own components
		resolve: { alias: [{ find: /^.*\/VPDocFooterLastUpdated\.vue$/, replacement: fileURLToPath(new URL('./theme/components/LastUpdated.vue', import.meta.url)) }] },
		server: {
			proxy: {
				// Every sidecar, matched by shape rather than by a list that would need editing here and in downloads.js both. Reached only for what stagedSidecars above did not find on this machine.
				'^/fuji\\.[a-z0-9_.]+\\.json$': { target: origin, changeOrigin: true },
			},
		},
	},

	// Open Graph tags on every page, so a link to an article pasted into a chat or a feed shows its title and description as a card; VitePress adds none of its own. The title and description are the page's own frontmatter where a page has any, and the site's where it has none, and the address is the page's on fujidesktop.app with the .html the server needs, since cleanUrls is off above
	transformPageData(pageData) {
		let path = pageData.relativePath.replace(/index\.md$/, '').replace(/\.md$/, '.html')
		let title = pageData.frontmatter.title || pageData.title || 'Fuji'
		let said = pageData.frontmatter.description || pageData.description || description
		pageData.frontmatter.head ??= []
		pageData.frontmatter.head.push(
			['meta', { property: 'og:type', content: path ? 'article' : 'website' }],
			['meta', { property: 'og:site_name', content: 'Fuji' }],
			['meta', { property: 'og:title', content: title }],
			['meta', { property: 'og:description', content: said }],
			['meta', { property: 'og:url', content: origin + '/' + path }],
			['meta', { name: 'twitter:card', content: 'summary' }],
		)
	},

	themeConfig: {
		outline: 'deep',//the outline on the right lists every heading level rather than h2 alone, so the macOS and Windows steps on the download page appear under their section
		origin,// not a theme setting; themeConfig is just how VitePress hands a value of our own to the app, where useData().theme reads it

		search: { provider: 'local' },// an index built at build time and searched in the browser, with no outside service
		editLink: { pattern: 'https://github.com/zootella/fuji/edit/main/site/docs/:path', text: 'Edit this page on GitHub' },// under every page, a link to its source, so a reader who finds a wrong word can fix it

		// https://vitepress.dev/reference/default-theme-config
		nav: [
			{ text: 'Home', link: '/' },
		],

		// Three sections. User Guide is how to use fuji and the inventions in its design. Craftsmanship
		// holds the papers: each runs from the history of pictures, sound and personal computing into
		// how fuji builds the thing and what was measured to decide it, ordered from the most engineering
		// to the most historical, and the heading names the attention to detail they share rather than
		// the form. About is the vibe. One of the pages is a stub carrying only its title.
		//
		// A fourth section, Examples, held VitePress's two starter pages and a Code Examples page of
		// real fuji source that the site's type and colors were judged against. All three are deleted
		// now that they have served their turn.
		//
		// Links are written without .html and VitePress appends it, because cleanUrls is off above.
		sidebar: [
			{
				text: 'User Guide',
				items: [
					{ text: 'Download Fuji', link: '/download-fuji' },
					{ text: 'Diamond Table', link: '/diamond-table' },
					{ text: 'Zoom', link: '/zoom' },
					{ text: 'Bike Lock', link: '/bike-lock' },
				],
			},
			{
				text: 'Craftsmanship',
				items: [
					{ text: 'Design Choices', link: '/design-choices' },
					{ text: 'Image Fidelity', link: '/image-fidelity' },
					{ text: 'Gamma', link: '/gamma' },
					{ text: 'Ben Day', link: '/ben-day' },
					{ text: 'File Types', link: '/file-types' },
					{ text: 'Free Software', link: '/free-software' },
					{ text: 'List and Tree', link: '/list-and-tree' },
					{ text: 'Security', link: '/security' },
					{ text: 'Erase', link: '/erase' },
					{ text: 'Always Offline', link: '/always-offline' },
					{ text: 'How Hashes Work', link: '/how-hashes-work' },
				],
			},
			{
				text: 'About',
				items: [
					{ text: 'Meet Aki', link: '/meet-aki' },
				],
			},
		],

		// the application's repository, the same one the home page's GitHub link points at
		socialLinks: [
			{ icon: 'github', link: 'https://github.com/zootella/fuji' },
		],
	},
})
