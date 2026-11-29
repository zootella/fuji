<script setup>//the tiles of one bucket, flowing like words: flow.js in plastic decides each tile's kind and size and makes its pixels, and this places and draws them

import {reactive, onMounted, onBeforeUnmount} from 'vue'
import {flowMake, flowFill, flowClose, flowCanvas, flowRefuse, flowImgSize, flowDetails} from '../plastic/flow.js'
import {logTrouble} from '../brass/log.js'
import {xy, thinSpace} from '../plastic/library.js'
import {labelPut} from '../fuji-components/label.js'

const props = defineProps({
	files: {type: Array, required: true},//the listing's entries, in the pager's order, and never from two folders
})
const emit = defineEmits(['bytes', 'refused'])//what this bucket's canvases cost so far, sent up as each one is sized, and how many of its files could not be shown, sent up as each is refused, both for the bucket's caption

const flow = flowMake({files: props.files, watched: reactive, onBytes: bytes => emit('bytes', bytes), onRefused: refused => emit('refused', refused)})//reactive, so the template hears a tile change when the flow changes one

onMounted(() => { flowFill(flow).catch(error => logTrouble('TestFlow: filling a bucket', error)) })//the top gate for this bucket: anything that escapes a tile's work lands here, loudly
onBeforeUnmount(() => flowClose(flow))

function flowImgLoad(tile, event) { flowImgSize(flow, tile, xy(event.target.naturalWidth, event.target.naturalHeight)) }//the engine has loaded an img tile, and knows its picture's size

function flowLabel(said) {//a ref that puts a caption line's runs into its element as the flow renders, every space a thin one, since a caption is proportional text with little room under a narrow thumbnail and nothing in it lines up; said is worked out in the render itself rather than in here, so vue hears what it was read from, a tile's size arriving among them, and renders again when that changes
	let thin = said.map(run => typeof run == 'string' ? run.replaceAll(' ', thinSpace) : run)
	return el => { if (el) labelPut(el, thin) }
}

</script>
<template>

<!-- every tile names its path in data-path, on the cell that holds the picture and its caption, which is how the sheet knows which one was double-clicked without a handler on each. items-start so a short cell keeps its own height instead of stretching to the tallest in its row; the spacing is myFlow's, in style.css with the tile's own rules -->
<div class="myFlow flex flex-wrap items-start" :style="{'--beam': flow.beam + 'px'}">
	<template v-for="tile in flow.tiles" :key="tile.path"><div v-if="tile.kind != 'refused'" class="myCell flex flex-col" :data-path="tile.path" :style="tile.css ? {width: tile.css.x + 'px'} : null"><!-- a refused file has no cell at all, so the rows close over it; the caption above the bucket says how many. The cell takes the img's width as its own rather than from the img, because WebKit does not re-lay out a shrink-to-fit flex item when its img goes from no intrinsic size to an explicit one: an svg with a viewBox and no width or height lays out at 0 by 0 under the cap, the cell at 0 wide, and when the fit's size goes on the img it grows and the cell does not, so the drawing hangs over the next cell and the caption, as wide as the cell, is nothing. Measured 2026-10-06 on the Mac mini in a WKWebView with the flow's own structure: the cell stayed at 0 a frame later with the img sized, and laid out at once with its own width set. A canvas never meets this, since its size changes through its attributes, which WebKit treats as an intrinsic change -->
		<canvas v-if="tile.kind == 'native' || tile.kind == 'page'"
			:ref="el => flowCanvas(flow, tile.path, el)"
			class="myTile myPictureFrame" width="0" height="0"
		></canvas>
		<img v-else-if="tile.kind == 'img' && tile.url" class="myTile myPictureFrame" :class="{myImg: !tile.css}" :src="tile.url" :style="tile.css ? {width: tile.css.x + 'px', height: tile.css.y + 'px'} : {}" @load="flowImgLoad(tile, $event)" @error="flowRefuse(flow, tile, 'the engine could not show it')" />
		<div class="myCaption mySans"><!-- always the same lines, each its own text rather than one text wrapped, so every caption is the same height and each line is cut on its own -->
			<div class="myCaptionLine" :ref="flowLabel([tile.file.name])"></div>
			<div class="myCaptionLine" :ref="flowLabel(flowDetails(tile))"></div><!-- both lines runs, which label.js puts in as text and small spans; empty in the template, so vue leaves what it puts there alone -->
		</div>
	</div></template>
</div>

</template>
<style scoped>

.myImg { /* an img tile until flowImgLoad has sized it, which is the moment between the url and the load */
	max-width: var(--beam); /* only ever shrinks: a square lands on the beam, a wide one hits the limit on width alone, and an image already smaller keeps its own size */
	max-height: var(--beam);
}

</style>
