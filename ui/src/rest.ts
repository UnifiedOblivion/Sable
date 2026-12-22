import { getContext, setContext } from 'svelte'

/** Whether the desktop preview has gone unwatched long enough to hold still. CSS loops are paused
 *  by the stage itself; the drawings that run their own clock ask here. */
type Rest = { readonly on: boolean }
const channel = Symbol('stage at rest')
export const provideRest = (rest: Rest) => { setContext(channel, rest) }
export const restOf = (): Rest => getContext<Rest | undefined>(channel) ?? { on: false }
/** Long enough to watch a state play through. */
export const REST_AFTER = 12_000
