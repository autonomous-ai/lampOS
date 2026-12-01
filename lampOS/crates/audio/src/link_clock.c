// Read one paired hardware-link and CLOCK_MONOTONIC observation. ALSA may
// silently substitute its DMA estimate. Only the actual measured link qualifies.
#include <stdint.h>
#include <sys/ioctl.h>
#include <time.h>
#include <sound/asound.h>

static uint64_t nanos(struct timespec t) {
    if (t.tv_sec < 0 || t.tv_nsec < 0 || t.tv_nsec >= 1000000000 ||
        (uint64_t)t.tv_sec >= UINT64_MAX / 1000000000)
        return 0;
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

int lamp_capture_link(int fd, uint64_t out[7]) {
    struct snd_pcm_status s = {0};
    // Linux snd_pcm_unpack_audio_tstamp_config: low nibble is type,
    // bit 4 requests inclusion of the device-reported delay to the ADC.
    s.audio_tstamp_data = SNDRV_PCM_AUDIO_TSTAMP_TYPE_LINK | (1U << 4);
    if (ioctl(fd, SNDRV_PCM_IOCTL_STATUS_EXT, &s) < 0 ||
        s.state != SNDRV_PCM_STATE_RUNNING)
        return 0;
    if (s.delay < 0 || (uint64_t)s.delay < (uint64_t)s.avail)
        return 0;
    out[0] = s.appl_ptr;
    out[1] = nanos(s.audio_tstamp);
    out[2] = nanos(s.tstamp);
    out[3] = s.audio_tstamp_accuracy;
    out[4] = (uint64_t)s.delay;
    out[5] = s.audio_tstamp_data >> 16;
    out[6] = nanos(s.trigger_tstamp);
    return 1;
}
