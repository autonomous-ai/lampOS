#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <espeak-ng/speak_lib.h>

static long frames = 0;
static int callback(short *wav, int count, espeak_EVENT *events) {
    if (wav) frames += count;
    for (const espeak_EVENT *e = events; e->type != espeakEVENT_LIST_TERMINATED; ++e) {
        if (e->type == espeakEVENT_WORD)
            printf("WORD %d %d %d\n", e->text_position, e->length, e->audio_position);
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 3) return 1;
    int rate = espeak_Initialize(AUDIO_OUTPUT_SYNCHRONOUS, 20, argv[1], espeakINITIALIZE_DONT_EXIT);
    if (rate <= 0 || espeak_SetVoiceByName("en-us") != EE_OK) return 2;
    espeak_SetSynthCallback(callback);
    unsigned int flags = espeakCHARS_UTF8 | espeakENDPAUSE;
    if (espeak_Synth(argv[2], strlen(argv[2]) + 1, 0, POS_CHARACTER, 0, flags, NULL, NULL) != EE_OK)
        return 3;
    printf("DONE %d %ld\n", rate, frames);
    espeak_Terminate();
    return frames <= 0;
}
