//a search for a keyword in the names beneath a folder: where the folder's drive keeps its drive index, the update that brings the drive index up to date for the folder, and the search's results; brass/index.js carries the commands across, and SearchPanel.vue shows what this holds

import {ref, shallowRef} from 'vue'
import {appLocalDataDir} from '@tauri-apps/api/path'
import {Time} from '@zootella/ergo'//small helpers from the ergo project, the same in every language fuji is written in
import {indexUpdate, indexProgress, indexStop, indexFind, indexClose} from '../brass/index.js'
import {diskVolume, diskStat, diskMkdir, diskHide} from '../brass/disk.js'
import {log, logTrouble} from '../brass/log.js'
import {forwardize, platform} from './library.js'
import {brandStem} from './brand.js'

/*
Three names, each for one thing, here and wherever fuji writes about this.

A search is what the user does: a folder, a keyword, the Search button, and results. A result is a file or a folder beneath that folder whose own name holds the keyword.

The drive index is what a search reads: a record of the names on one drive, one for the whole drive and never one for a folder, though it may know some folders and not yet others. It lives on the drive it describes. On the drive that holds fuji's own data folder, which is the drive the system started from, it is a file in that folder, since that drive's top is no place for a program's folder and is read-only on the Mac. On any other drive it is a file in a folder named .fuji at the drive's top, and only where the user asked for one there, with searchKeep. A drive with neither has no drive index, and a search there still works: fuji reads the folder into memory and searches that, and nothing is saved. Rust takes a database's path or a blank one, and where that points is decided here.

An update is what makes the drive index true for a folder. It lists that folder and every folder beneath it and corrects the drive index a folder at a time, in Rust: the first update of a folder fills it in, and a later one changes only what changed. It lists every folder every time, since nothing a file system offers says truly, on every drive, that a folder's contents are the same as before.

A search and an update run side by side, and neither is the other. Pressing Search asks the drive index at once, and starts an update for the folder unless one is already running for it. The update never hears the keyword. While it runs, the search is asked again every searchAskEvery, so results appear as the drive index fills in, and once more when it ends, when the results are complete as of that moment. Choosing another folder stops the update, which keeps what it corrected.

One search and one update at a time: this module is the window's, and a second window has its own.
*/

const searchFile = `${brandStem}.db`//fuji.db, the database file a drive index is kept in, named for the program and not for what it holds, since the rows are made to take more than names beside them
const searchPage = 200//how many results one question brings back, a few screenfuls; the count is of them all, and searchMore brings the next
const searchReadEvery = 100*Time.millisecond//how often an update's counts are read while it runs: a read is a few numbers handed across and costs the update nothing, and this often the counts are seen to move
const searchLogEvery = 10*Time.second//how often a running update writes its counts to the log, so a log read afterward, or beside the run in a development build, says how fast a drive was read
const searchAskEvery = 5*Time.second//how often the search is asked again while an update is changing the drive index: each question reads every name beneath the folder and the update waits while it does, so this is seldom enough that the update barely notices

export const searchFolder       = ref('')//the folder to search, blank before the first
export const searchPlace        = ref(null)//where this folder's drive keeps its drive index, {volume, root, database, skip, kept}: kept is Data for fuji's data folder, Drive for the drive's own .fuji folder, and Memory for a drive with no drive index, where database is blank
export const searchKeyword      = ref('')//the keyword of the search on screen, blank before the first
export const searchState        = ref('')//the search: blank before the first, Searching while its first answer is on the way, Done once results are on screen
export const searchCount        = ref(0)//how many names beneath the folder hold the keyword, by the drive index as it stands
export const searchHits         = shallowRef([])//the first of them, [{path, kind}], as many as have been asked for
export const searchUpdate       = ref(null)//the update's counts, {folders, names, added, removed, refused, expect, path, updating, stopped, done}, or null before the first
export const searchUpdateState  = ref('')//the update: blank before the first, Updating while it runs, Updated once it reached the end, Stopped when it was stopped short, Failed when it could not run
export const searchUpdateTime   = ref(0)//how long the update has run, or ran, in milliseconds
export const searchUpdateEnded  = ref(0)//when it ended, in milliseconds since 1970, or 0
export const searchTrouble      = ref('')//why an update or a question failed

let searchGeneration = 0//goes up with every new folder, and a copy goes with each piece of work, so an update or an answer for a folder since replaced sees the number moved on and stops
let searchUpdating = null//the promise of the update under way, which resolves when it ends however it ends
let searchAsking = false; let searchAskAgain = false//one question in flight at a time, and whether another was wanted meanwhile

/// Choose the folder to search: stop the update under way, forget the search on screen, and find where the folder's drive keeps its drive index. Nothing starts until Search
export async function searchChoose(folder) {
	if (typeof folder != 'string' || !folder.trim()) throw new Error(`search: expected a folder: ${folder}`)
	let generation = ++searchGeneration
	await _searchHalt()
	if (generation != searchGeneration) return//another folder was chosen while this one waited
	searchFolder.value = folder; searchPlace.value = null; searchTrouble.value = ''
	searchKeyword.value = ''; searchState.value = ''; searchCount.value = 0; searchHits.value = []
	searchUpdate.value = null; searchUpdateState.value = ''; searchUpdateTime.value = 0; searchUpdateEnded.value = 0
	try {
		let place = await _searchPlace(folder)
		log(`search: a folder was chosen, its drive index kept in ${place.kept}`)//which of the three, and never where, since a path names the user and the drive
		if (generation == searchGeneration) searchPlace.value = place
	} catch (error) { if (generation == searchGeneration) searchTrouble.value = String(error); logTrouble('search: finding the drive index', error) }
}

/// Search the folder for a keyword: ask the drive index now, and start an update for the folder unless one is running
export async function searchRun(keyword) {
	keyword = String(keyword).trim()
	if (!searchPlace.value || !keyword) return
	searchKeyword.value = keyword; searchState.value = 'Searching'; searchTrouble.value = ''
	if (!searchUpdating) searchUpdateStart()
	await _searchAsk()
}

/// Update the drive index for the folder from the folder's top; the Search button starts one, and so does asking for one again
export function searchUpdateStart() {
	let place = searchPlace.value, folder = searchFolder.value, generation = searchGeneration
	if (!place || searchUpdating) return
	let running = true
	let began = Date.now()
	searchUpdate.value = null; searchUpdateState.value = 'Updating'; searchUpdateTime.value = 0; searchUpdateEnded.value = 0
	searchTrouble.value = ''//what stopped the update before this one says nothing about this one
	log(`search: an update began, drive index kept in ${place.kept}`)
	searchUpdating = indexUpdate(place.database, place.root, folder, place.skip).then(progress => {
		log(`search: the update ${progress.done ? 'finished' : 'stopped'} after ${Date.now() - began}ms, ${progress.folders} folders, ${progress.names} names, ${progress.added} added, ${progress.removed} removed, ${progress.refused} unreadable`)//counts and never a name, since the names are the user's
		if (generation != searchGeneration) return
		searchUpdate.value = progress
		searchUpdateState.value = progress.done ? 'Updated' : 'Stopped'
	}, error => {
		logTrouble('search: updating', error)
		if (generation != searchGeneration) return
		searchUpdateState.value = 'Failed'; searchTrouble.value = String(error)
	}).finally(() => {
		running = false; searchUpdating = null
		if (generation == searchGeneration) { searchUpdateTime.value = Date.now() - began; searchUpdateEnded.value = Date.now() }
	})
	let mine = searchUpdating//this update's own promise, since the name is another's once this one ends
	let watch = async () => {
		let asked = Date.now(), corrected = 0, logged = Date.now()
		while (running) {
			await new Promise(resolve => setTimeout(resolve, searchReadEvery))
			if (!running || generation != searchGeneration) break
			let progress = await indexProgress(place.database, place.root)
			if (!running || generation != searchGeneration || !progress) break
			searchUpdate.value = progress; searchUpdateTime.value = Date.now() - began
			if (Date.now() - logged >= searchLogEvery) { logged = Date.now(); log(`search: updating, ${Date.now() - began}ms in, ${progress.folders} of about ${progress.expect} folders, ${progress.names} names, ${progress.added} added, ${progress.removed} removed, ${progress.refused} unreadable`) }
			let now = progress.added + progress.removed
			if (searchKeyword.value && now != corrected && Date.now() - asked >= searchAskEvery) { corrected = now; asked = Date.now(); _searchAsk() }//the drive index changed, so the results may have
		}
		await mine//the update's own end, so the question below reads what it left
		if (generation == searchGeneration && searchKeyword.value) await _searchAsk()//once more, when the drive index is as true as the update made it
	}
	watch().catch(error => logTrouble('search: reading how the update is going', error))
}

/// Stop the update under way, which keeps what it corrected
export function searchStop() {
	let place = searchPlace.value
	if (place) indexStop(place.database, place.root).catch(error => logTrouble('search: stopping', error))
}

/// Bring the next page of results after the ones on screen
export async function searchMore() {
	let place = searchPlace.value, keyword = searchKeyword.value, have = searchHits.value
	if (!place || !keyword || have.length >= searchCount.value) return
	try {
		let found = await indexFind(place.database, place.root, searchFolder.value, keyword, have.length, searchPage)
		if (searchHits.value != have) return//the results on screen were replaced while this was asked, and its page belongs after a list that is gone
		searchCount.value = found.count; searchHits.value = [...have, ...found.hits]
	} catch (error) { searchTrouble.value = String(error); logTrouble('search: asking for more', error) }
}

/// Keep a drive index on the folder's drive from now on: make the .fuji folder at its top, which the user asked for by name, and start an update that fills a file there
export async function searchKeep() {
	let place = searchPlace.value, folder = searchFolder.value, keyword = searchKeyword.value
	if (!place || place.kept != 'Memory') return
	try {
		await _searchHalt()
		let home = _searchHome(place.volume)
		await diskMkdir(home)
		await diskHide(home).catch(error => logTrouble('search: hiding the folder a drive index is kept in', error))//its dot hides it on the Mac and Linux, and Windows needs the mark; a folder left in sight still keeps its drive index, so this failing stops nothing
		await indexClose('', place.root)//what was read into memory has done its work
		await searchChoose(folder)
		if (keyword) await searchRun(keyword); else searchUpdateStart()
	} catch (error) { searchTrouble.value = String(error); logTrouble('search: keeping a drive index on the drive', error) }
}

async function _searchAsk() {//ask the drive index for the results as it stands now; a question already in flight finishes first, and one more follows it
	if (searchAsking) { searchAskAgain = true; return }
	searchAsking = true
	try {
		do {
			searchAskAgain = false
			let generation = searchGeneration, place = searchPlace.value, keyword = searchKeyword.value
			if (!place || !keyword) continue
			let began = performance.now()
			let found = await indexFind(place.database, place.root, searchFolder.value, keyword, 0, searchPage)
			log(`search: asked, ${found.count} results in ${Math.round(performance.now() - began)}ms`)
			if (generation != searchGeneration || keyword != searchKeyword.value) continue//an answer to a question no longer the one on screen
			searchCount.value = found.count; searchHits.value = found.hits; searchState.value = 'Done'
		} while (searchAskAgain)
	} catch (error) { searchTrouble.value = String(error); searchState.value = 'Done'; logTrouble('search: asking', error) }
	finally { searchAsking = false }
}

function _searchHome(volume) { return `${volume.replace(/\/$/, '')}/.${brandStem}` }//.fuji, the folder a drive index is kept in at the top of a drive

async function _searchPlace(folder) {//where this folder's drive keeps its drive index
	let volume = await diskVolume(folder)
	let data = forwardize(await appLocalDataDir()).replace(/\/$/, '')//the folder each platform gives an application for what it keeps on this computer
	if (_searchSame(volume, await diskVolume(data))) {//the drive fuji's own data is on
		if (!await diskStat(data).then(() => true, () => false)) await diskMkdir(data)
		return {volume, root: volume, database: `${data}/${searchFile}`, skip: [data], kept: 'Data'}
	}
	let home = _searchHome(volume)
	let there = await diskStat(home).then(stat => stat.is_dir, () => false)//there only where the user asked for it
	return {volume, root: volume, database: there ? `${home}/${searchFile}` : '', skip: [home], kept: there ? 'Drive' : 'Memory'}//and what fuji keeps for itself is left out of every search either way
}

function _searchSame(a, b) { return platform() == 'windows' ? a.toLowerCase() == b.toLowerCase() : a == b }//whether two volumes' tops are one: Windows spells a drive's letter in either case and means the same drive, where the Mac and Linux tell two folders apart by case

async function _searchHalt() {//stop the update under way and wait for it to end
	if (!searchUpdating) return
	searchStop()
	await searchUpdating
}
