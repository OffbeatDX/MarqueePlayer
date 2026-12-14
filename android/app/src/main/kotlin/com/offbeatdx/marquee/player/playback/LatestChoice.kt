package com.offbeatdx.marquee.player.playback

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * A choice that takes a moment before it plays (a station's playlist, fetched first): its result
 * applies only while it is still the latest choice. A later one ([start] again, or [supersede] for
 * another station, a new queue, Stop) drops it, even when its fetch ends afterwards, so a slow
 * station never takes over from what was chosen after it. Used on one thread (the service's main).
 */
class LatestChoice(private val scope: CoroutineScope) {
    private var generation = 0L
    private var job: Job? = null

    /**
     * Runs [work] for a new choice, dropping the one pending; [onResult] or [onFailure] runs only if
     * no other choice came meanwhile.
     */
    fun <R> start(work: suspend () -> R, onFailure: (Exception) -> Unit, onResult: (R) -> Unit) {
        supersede()
        val mine = generation
        job = scope.launch {
            val result = try {
                work()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (mine == generation) onFailure(e)
                return@launch
            }
            if (mine == generation) onResult(result)
        }
    }

    /** A later choice: the pending one, if any, is dropped. True when there was one. */
    fun supersede(): Boolean {
        generation++
        val dropped = job?.isActive == true
        job?.cancel()
        job = null
        return dropped
    }
}
