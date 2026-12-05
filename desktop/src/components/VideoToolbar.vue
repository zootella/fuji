<script setup> // The video window's toolbar of controls, which VideoWindow.vue places beneath the screen or beside it. For now it shows the path of the video, or the window's own name when it holds none, and a button for each shape the placeholder screen can take, while the window's layout is built.

import {backize} from '../plastic/library.js'
import {brandName} from '../plastic/brand.js'

/*
The toolbar lays out what is inside it and nothing else. Where it goes in the window, and how much room it has there, are VideoWindow.vue's, which gives it a box and never asks what it holds, so nothing in here can take room from the video. This element fills that box, and whatever does not fit in it is the toolbar's own to wrap, scroll or leave out.
*/
defineProps({
	path: {type: String, default: ''}, // The video the window holds, forwardized; blank for a window with none.
	aspects: {type: Array, required: true}, // The shapes to offer, each a width to a height as x and y.
	aspect: {type: Object, required: true}, // The one of them the screen has now.
})
const emit = defineEmits(['aspect']) // The shape of the button pressed, for the window to give its screen.

const placeholderName = [...`${brandName}video`.toUpperCase()].join(' ') // What the toolbar shows while the window holds no video: the product's name and the word, a letter at a time, F U J I V I D E O.

</script>
<template>

<div class="myToolbar wrap-break-word"><!-- Its text in plain flow from the top left, wrapping a long path at the toolbar's width. -->
	{{path ? backize(path) : placeholderName}}
	<div class="flex flex-wrap gap-1"><!-- A button for each shape. A press on one is the button's, never a drag of the window or half of a double click, as onPress and onDouble in VideoWindow.vue say. -->
		<button v-for="a in aspects" :key="`${a.x}:${a.y}`" class="myAspect" tabindex="-1" :aria-pressed="a == aspect || null" @click="emit('aspect', a)">{{a.x}}:{{a.y}}</button>
	</div>
</div>

</template>
<style scoped>

.myToolbar { width: 100%; height: 100%; color: black; } /* The whole of the box the window gives it, its text black on the gray the window paints that box for now. */
.myAspect { padding: 2px 8px; border: 1px solid black; } /* Plain, to be clicked and no more, while the layout is what is being built. */
.myAspect:hover { background-color: white; }
.myAspect[aria-pressed="true"] { background-color: black; color: white; } /* The shape the screen has now. */

</style>
