<script setup>//fuji's window mocked in dark, with a button for each face it has stood on, so the grays that never moved can be judged by eye on each: the bars, the tree and the list are fuji's own components, and every other color is the stylesheet's, untouched

import {ref, computed, onMounted, onBeforeUnmount} from 'vue'
import {paletteColors, paletteValue} from './palette.js'
import PaletteMenu from './PaletteMenu.vue'
import FujiBar from '../../desktop/src/fuji-components/FujiBar.vue'
import FujiList from '../../desktop/src/fuji-components/FujiList.vue'
import FujiTree from '../../desktop/src/fuji-components/FujiTree.vue'
import {listMake, listRows} from '../../desktop/src/fuji-components/list.js'
import {treeMake, treeRoots} from '../../desktop/src/fuji-components/tree.js'
import {xy, sayCaptionDay, sayCaptionSize, sayDimensions, middleDot, thinSpace} from '../../desktop/src/plastic/library.js'

const faces = [//each dark face fuji has had, and where it came from
	{value: '#2c2c2c', from: "Zed's ground, its tint out"},
	{value: '#222222', from: "a step from Finder's list"},
	{value: '#1e1e1e', from: 'the gray AppKit gives a list'},
]
const written = paletteColors.find(c => c.name == 'face').value//the face as the stylesheet declares it, both halves, put back as this tab goes away
const today = paletteValue('face', 'dark')//the dark half, which starts chosen
const chosen = ref(faces.some(f => f.value == today) ? today : faces[0].value)
function choose(value) {//on the root, where every color that names the face is worked out, a menu's card among them, so the whole page follows, and a menu a bar opens at the end of the page with it
	chosen.value = value
	document.documentElement.style.setProperty('--color-face', `light-dark(#ffffff, ${value})`)
}
onMounted(() => choose(chosen.value))
onBeforeUnmount(() => document.documentElement.style.setProperty('--color-face', written))

const grays = ['surface', 'border-quiet', 'border', 'text-faint', 'text-placeholder', 'text-muted', 'text']//the grays named for a job that came from Zed, quietest first
const level = hex => parseInt(hex.slice(1, 3), 16)//a neutral gray's one number, of 255
const distances = computed(() => grays.map(name => {
	let value = paletteValue(name, 'dark')
	return {name, value, above: level(value) - level(chosen.value)}
}))

const compare = (a, b) => a.name.localeCompare(b.name)
const kb = 1024
const columns = [
	{key: 'name', title: 'Name', compare, width: 280},
	{key: 'size', title: 'Size', say: bytes => `${Math.round(bytes / kb).toLocaleString('en-US')} KB`, align: 'right', width: 110},
	{key: 'modified', title: 'Date', say: day => day, width: 130},
]
const list = listMake({identity: 'name', columns, onSelect: () => {}, onSort: () => {}, onMenu: () => {}, onTrouble: error => console.error(error)})
const tree = treeMake({identity: 'path', compare, onTrouble: error => console.error(error)})
onMounted(() => {
	let kinds = ['scan', 'wallpaper', 'screenshot', 'cover', 'sprite', 'map']
	listRows(list, Array.from({length: 60}, (_, i) => ({name: `${kinds[i % kinds.length]} ${String(i + 1).padStart(3, '0')}.png`, size: (37 + i * 91 % 2000) * kb, modified: `2004-${String(i % 12 + 1).padStart(2, '0')}-${String(i % 28 + 1).padStart(2, '0')}`})))
	let folder = (name, ...children) => ({name, children})
	let roots = [
		folder('Pictures', folder('1999', folder('Summer'), folder('Winter')), folder('2004', folder('Screenshots'), folder('Wallpapers')), folder('Scans', folder('Manuals'), folder('Magazines')), folder('Unsorted')),
		folder('Downloads', folder('Album'), folder('Archive')),
		folder('Video'),
	]
	let path = (folders, above) => { for (let f of folders) { f.path = `${above}/${f.name}`; path(f.children, f.path) } }//a folder's identity, since names repeat
	path(roots, '')
	treeRoots(tree, roots)
})

const beam = 160//css pixels, the length each thumbnail's longer side is fitted to
const shapes = [[4, 3], [3, 2], [3, 4], [16, 9], [1, 1], [2, 3], [4, 3], [5, 4], [16, 10], [3, 2], [9, 16], [4, 5], [16, 9]]//width to height, the shapes pictures commonly come in, the usual ones more than once
const caption = {font: {capitals: false}, time: {clock: 'Local12'}}//the two settings a caption reads, at their factory values
const tiles = Array.from({length: 96}, (_, i) => {//thumbnails of many shapes, each with the caption fuji writes under one: its name, then its day, its size and its picture's size, through the same helpers
	let [w, h] = shapes[i % shapes.length]
	let small = i == 40 ? 3 : 1//a picture smaller than the beam, which keeps its own size, and is rare
	let css = w >= h ? xy(Math.round(beam / small), Math.round(beam / small * h / w)) : xy(Math.round(beam / small * w / h), Math.round(beam / small))
	let natural = xy(css.x * (small == 1 ? 10 : 1), css.y * (small == 1 ? 10 : 1))
	let parts = [sayCaptionDay(Date.UTC(2004, 0, 5 + i * 9, 20), caption), sayCaptionSize((41 + i * 137 % 9000) * 1024, caption), [sayDimensions(natural)]]
	let thin = text => text.replaceAll(' ', thinSpace)//every space a thin one, as TestFlow.vue's flowLabel makes them
	return {css, name: thin(`picture ${String(i + 1).padStart(3, '0')}.png`), details: thin(parts.map(part => part.join('')).join(` ${middleDot} `))}
})

</script>
<template>

<div>
	<h1>Dark Face</h1>
	<p>Fuji's window in dark, on each face it has had. Every other color is the stylesheet's own and does not move, so what changes from one button to the next is how far the panels, the lines and the text stand from the ground under them. The bars, the tree and the list are fuji's own and work: click a row, open a folder, open a menu. A menu a bar opens is drawn at the end of the page, in the system's light or dark, so the Edit menu is also drawn open in place.</p>
	<div class="myChoices">
		<button v-for="f in faces" :key="f.value" class="myButton" :aria-pressed="f.value == chosen" @click="choose(f.value)"><span class="myFixedWidth">{{f.value}}</span> {{f.from}}<template v-if="f.value == today">, the stylesheet's now</template></button>
	</div>
	<div class="myDistances myFixedWidth"><span v-for="d in distances" :key="d.name">{{d.name}} {{d.value}}, {{d.above}} above the face</span></div>

	<div class="myWindow mySans">
		<FujiBar name="Menu Bar" class="myBar" />
		<FujiBar name="Toolbar" class="myBar" :pressed="['Folders']">
			<template #panel><p class="myPanelNote">The bench draws this panel.</p></template>
		</FujiBar>
		<div class="myViews">
			<FujiTree class="myTreePlace" :tree="tree" />
			<div class="mySplit"></div>
			<FujiList class="myListPlace" :list="list" />
			<div class="mySplit"></div>
			<div class="mySide">
				<div class="myCard">
					<div class="myHeading">A card on surface</div>
					<div class="myMuted">Text that steps back, in text-muted.</div>
					<div class="myPlaceholder">A caption, in text-placeholder.</div>
					<div class="myFaint">The quietest text, in text-faint.</div>
					<div class="myLine"></div>
					<div class="myMuted">Above, a line in border.</div>
					<div class="myLineQuiet"></div>
					<div class="myMuted">Above, a line in border-quiet.</div>
					<div class="myButtons"><button class="myButton">A button</button><button class="myButton" aria-pressed="true">In force</button></div>
				</div>
				<div class="myHeading">Text on the face</div>
				<div class="myMuted">Text that steps back, in text-muted.</div>
				<div class="myPlaceholder">A caption, in text-placeholder.</div>
				<div class="myFaint">The quietest text, in text-faint.</div>
				<PaletteMenu name="Edit Menu" lit="Copy" />
			</div>
		</div>
	</div>

	<h2>The contact sheet</h2>
	<p>Thumbnails with nothing in them, as a picture that is all clear pixels shows, so the sheet's ground comes through each one and its frame and its shadow are all there is to see. The frame is fuji-frame, {{paletteValue('fuji-frame', 'dark')}} in dark, 1 css pixel wide and square at its corners here on trial, where fuji's is 2 wide and rounded, and the shadow fuji-shade, {{paletteValue('fuji-shade', 'dark')}}. The ground is the face alone, flat.</p>
	<div class="myChoices">
		<button v-for="f in faces" :key="f.value" class="myButton" :aria-pressed="f.value == chosen" @click="choose(f.value)"><span class="myFixedWidth">{{f.value}}</span> {{f.from}}<template v-if="f.value == today">, the stylesheet's now</template></button>
	</div>
	<div class="mySheet mySans">
		<div v-for="(t, i) in tiles" :key="i" class="myCell">
			<div class="myTile" :style="{width: t.css.x + 'px', height: t.css.y + 'px'}"></div>
			<div class="myCaption mySans"><div class="myCaptionLine">{{t.name}}</div><div class="myCaptionLine">{{t.details}}</div></div>
		</div>
	</div>
</div>

</template>
<style scoped>

.myChoices { display: flex; flex-wrap: wrap; gap: 4px; margin-bottom: 8px }
.myDistances { display: flex; flex-wrap: wrap; gap: 0 24px; margin-bottom: 16px; color: var(--color-text-placeholder) }
.myWindow { color-scheme: dark; height: 720px; display: flex; flex-direction: column; border: 1px solid var(--color-border); background-color: var(--color-face); color: var(--color-text) } /* dark whatever the system is in, and tall enough to show a field of the face */
.myBar { flex: none; border-bottom: 1px solid var(--color-border) } /* the line under a bar, which the page that places a bar draws */
.myViews { flex: 1; min-height: 0; display: flex }
.myTreePlace { flex: none; width: 240px }
.myListPlace { flex: 1; min-width: 0 }
.mySplit { flex: none; width: 1px; background-color: var(--color-border) } /* the line between two views, as the bench draws it */
.mySide { flex: none; width: 300px; padding: 16px; display: flex; flex-direction: column; gap: 6px; overflow: auto }
.myCard { margin-bottom: 12px; padding: 12px; display: flex; flex-direction: column; gap: 6px; border: 1px solid var(--color-border); background-color: var(--color-surface) }
.myHeading { color: var(--color-text); font-weight: 600 }
.myMuted { color: var(--color-text-muted) }
.myPlaceholder { color: var(--color-text-placeholder) }
.myFaint { color: var(--color-text-faint) }
.myLine { border-top: 1px solid var(--color-border) }
.myLineQuiet { border-top: 1px solid var(--color-border-quiet) }
.myButtons { display: flex; gap: 4px; margin-top: 4px }
.myPanelNote { padding: 8px 12px }
.mySheet { color-scheme: dark; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 10px; padding: 8px; align-content: flex-start; min-height: 720px; border: 1px solid var(--color-border); background-color: var(--color-face) } /* the face alone, flat, with TestFlow.vue's myFlow for the spacing, copied; as tall as the window above, so the thumbnails stand in a field of the face */
.myCell { display: flex; flex-direction: column }
.myTile { outline: 1px solid var(--color-fuji-frame); outline-offset: 0; box-shadow: 4px 4px 12px var(--color-fuji-shade) } /* TestFlow.vue's myTile, copied, then changed here on trial: the frame 1 css pixel wide where fuji's is 2, and square corners where fuji's are rounded */
.myCell:hover .myTile { outline-color: var(--color-fuji-brand) }
.myCaption { width: 0; min-width: 100%; padding-top: 6px; color: var(--color-text-placeholder); cursor: default } /* TestFlow.vue's myCaption and myCaptionLine, copied */
.myCaptionLine { min-height: 1lh; white-space: pre; overflow: hidden; mask-image: linear-gradient(to right, black calc(100% - 2px), transparent) }

</style>
