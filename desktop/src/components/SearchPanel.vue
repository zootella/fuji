<script setup> // The search panel: a folder, a keyword and a Search button, the search's results, and the drive index with the update that brings it up to date; the search is plastic's search.js's, so it outlives the panel.

import {ref} from 'vue'
import {sayDuration} from '@zootella/ergo' // Small helpers from the ergo project, the same in every language fuji is written in.
import {searchFolder, searchPlace, searchKeyword, searchState, searchCount, searchHits, searchUpdate, searchUpdateState, searchUpdateTime, searchUpdateEnded, searchTrouble, searchChoose, searchRun, searchUpdateStart, searchStop, searchMore, searchKeep} from '../plastic/search.js'
import {dialogOpen} from '../brass/dialog.js'
import {picturesFolder} from '../brass/paths.js'
import {modelFolder} from '../plastic/model.js' // The folder the sheet shows, where the open box starts.
import {logTrouble} from '../brass/log.js'
import {brandName} from '../plastic/brand.js'
import {backize, sayCount} from '../plastic/library.js'

const typed = ref(searchKeyword.value) // What is in the box, which becomes the search's keyword at Search.

async function folderAsk() {
	try {
		let [chosen] = await dialogOpen({folder: true, start: searchFolder.value || modelFolder.value || await picturesFolder()})
		if (chosen) await searchChoose(chosen)
	} catch (error) { logTrouble('search panel: choosing a folder', error) }
}
function act(work) { Promise.resolve().then(work).catch(error => logTrouble('search panel', error)) } // A button's work, with whatever escapes it kept for the log.
function search() { act(() => searchRun(typed.value)) }

const copied = ref('') // The path last copied, while the pointer is still on it, so its row can say so.
function copy(path) { act(async () => { await navigator.clipboard.writeText(path); copied.value = path }) } // The path as the row shows it, in the platform's own form, ready to paste into a file box or a terminal.
function copySays(path) { return copied.value == path ? 'copied' : 'click to copy' }

const kept = () => searchPlace.value?.kept
const ready = () => Boolean(searchPlace.value) && kept() != 'Unwritable' // A folder is chosen, on a drive that can be searched.
function searchSay() { // The search, in a line.
	if (kept() == 'Unwritable') return 'Not available on this drive'
	if (searchState.value == 'Searching') return `Searching for "${searchKeyword.value}"…`
	if (searchState.value != 'Done') return 'No search yet'
	let more = searchUpdateState.value == 'Updating' ? (kept() == 'Memory' ? `, and more may appear as ${brandName} reads the folder` : ', and more may appear as the drive index updates') : ''
	return `${sayCount(searchCount.value)} ${searchCount.value == 1 ? 'result' : 'results'} for "${searchKeyword.value}"${more}`
}
function updateSay() { // The update, in a line; on a drive with no drive index the same work is only reading the folder, and says so.
	let state = searchUpdateState.value, update = searchUpdate.value, reading = kept() == 'Memory'
	if (!state) return ''
	if (state == 'Failed') return reading ? 'Could not read the folder' : 'Could not update'
	let time = sayDuration(searchUpdateTime.value, '#h #m #s')
	let counts = update ? `: ${sayCount(update.folders)}${update.expect > 1 && state != 'Updated' ? ` of about ${sayCount(update.expect)}` : ''} folders, ${sayCount(update.names)} names` : '' // The words of about give what the drive index knew of as the update began, which is nothing the first time.
	if (state == 'Updating') return `${reading ? 'Reading' : 'Updating'} for ${time}${counts}`
	if (state == 'Stopped') return `Stopped after ${time}${counts}`
	return `${reading ? 'Read' : 'Updated'} at ${new Date(searchUpdateEnded.value).toLocaleTimeString([], {hour: 'numeric', minute: '2-digit'})}, in ${time}${counts}`
}

</script>
<template>

<div class="myMono bg-face w-full h-full overflow-y-auto p-8 wrap-break-word"><!-- Only a word too long for a line, like a path, breaks inside. -->
	<h1 class="mb-8 text-text">{{brandName}} Search</h1>
	<div class="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-4 gap-y-2"><!-- minmax(0, 1fr), so a long path wraps rather than widening the column. -->
		<span>Folder</span>
		<span class="flex flex-wrap items-baseline gap-2"><span v-if="searchFolder" class="myCopy text-text" :data-says="copySays(backize(searchFolder))" @click="copy(backize(searchFolder))" @mouseleave="copied = ''">{{backize(searchFolder)}}</span><button class="myButton" @click="folderAsk">Choose…</button></span>
		<span>Find</span>
		<span class="flex items-baseline gap-2"><input type="text" v-model="typed" @keydown.enter="search" :disabled="!ready()" spellcheck="false" autocapitalize="off" autocomplete="off" class="myBox min-w-0 grow px-2 py-1" /><button class="myButton" :disabled="!ready() || !typed.trim()" @click="search">Search</button></span>
		<template v-if="searchPlace">
			<span class="mt-6">Search</span>
			<span class="mt-6 text-text">{{searchSay()}}</span>
			<span>Drive index</span>
			<span v-if="kept() == 'Memory'">None on this drive. {{brandName}} reads the folder for each search.</span>
			<span v-else class="myCopy" :data-says="copySays(backize(searchPlace.database))" @click="copy(backize(searchPlace.database))" @mouseleave="copied = ''">{{backize(searchPlace.database)}}</span>
			<template v-if="kept() == 'Unwritable'"><span></span><span>{{brandName}} can't write to this drive index on this computer, so it can't search this drive.</span></template>
			<template v-if="searchUpdateState">
				<span></span>
				<span class="flex flex-wrap items-baseline gap-2"><span>{{updateSay()}}</span><button v-if="searchUpdateState == 'Updating'" class="myButton" @click="searchStop">Stop</button><button v-else class="myButton" @click="act(searchUpdateStart)">{{kept() == 'Memory' ? 'Read again' : 'Update again'}}</button></span>
			</template>
			<template v-if="searchUpdateState == 'Updating'"><span></span><span class="myReading">{{searchUpdate?.path ? backize(searchUpdate.path) : ''}}</span></template><!-- The folder the update is reading, in a box tall enough for a long path, so a path that wraps to another line moves nothing beneath it. -->
			<template v-if="searchUpdate?.refused > 0"><span></span><span>{{sayCount(searchUpdate.refused)}} {{searchUpdate.refused == 1 ? "folder couldn't" : "folders couldn't"}} be read</span></template>
			<template v-if="kept() == 'Memory'"><span></span><span class="flex flex-wrap items-baseline gap-2"><button class="myButton" @click="act(searchKeep)">Keep a drive index on this drive</button><span>in a new folder, {{backize(searchPlace.skip[0])}}</span></span></template>
		</template>
	</div>
	<p v-if="searchTrouble" class="mt-4 text-fuji-warning">{{searchTrouble}}</p>
	<div v-if="searchHits.length" class="mt-8">
		<p v-for="hit in searchHits" :key="hit.path" class="myCopy" :class="hit.kind == 'Folder' ? 'text-text' : ''" :data-says="copySays(backize(hit.path))" @click="copy(backize(hit.path))" @mouseleave="copied = ''">{{backize(hit.kind == 'Folder' ? `${hit.path}/` : hit.path)}}{{hit.kind == 'Folder' || hit.kind == 'File' ? '' : ` (${hit.kind})`}}</p><!-- A folder ends in a slash, which backize turns with the rest of the path, so it is the platform's own. -->
		<p v-if="searchHits.length < searchCount" class="mt-4"><button class="myButton" @click="act(searchMore)">Show more</button></p>
	</div>
</div>

</template>
<style scoped>

.myBox { /* The keyword's box, drawn as the settings panel draws its own. */
	color: var(--color-text);
	background-color: var(--color-surface);
	border: 1px solid var(--color-border);
}

.myReading { /* The folder an update is reading: a box of a height that holds a long path, which grows only for one longer still. */
	min-height: 5lh;
	padding: 0 0.5em;
	background-color: var(--color-surface);
}
.myCopy { cursor: pointer; } /* A path a click copies, which says so under the pointer and says copied after. */
.myCopy:hover { background-color: var(--color-surface); }
.myCopy:hover::after {
	content: attr(data-says);
	margin-left: 1.5em;
	color: var(--color-text-placeholder);
}

</style>
