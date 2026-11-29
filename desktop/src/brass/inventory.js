import {invoke} from '@tauri-apps/api/core'

//an inventory of a folder's whole tree; inventory.rs is the long version

export function inventoryTake(folder, output, options) { return invoke('inventory_take', {folder, output, options}) }//resolves once it ends with its counts, {folders, files, bytes, size, read, path, stopped}
export function inventoryProgress(output) { return invoke('inventory_progress', {output}) }//the same counts so far, or null once it has ended
export function inventoryStop(output) { return invoke('inventory_stop', {output}) }//stops at its next read
