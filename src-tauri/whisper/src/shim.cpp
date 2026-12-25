// whisper.cpp takes its settings as large structs by value, whose layout
// changes between releases. They are filled in here, so Rust only passes
// pointers and numbers.
#include "whisper.h"
#include "aneforge/whisper-aneforge.h"

extern "C" {

whisper_context * rebost_whisper_load(const char * path) {
    return whisper_init_from_file_with_params_no_state(path, whisper_context_default_params());
}

int rebost_whisper_transcribe(whisper_context * context, whisper_state * state,
                              const float * samples, int count, const char * language, int threads,
                              ggml_abort_callback stopped, void * stopped_data) {
    whisper_full_params params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    params.greedy.best_of = 1;
    params.language = language;
    params.n_threads = threads;
    params.suppress_nst = true;
    params.print_progress = false;
    params.print_timestamps = false;
    params.abort_callback = stopped;
    params.abort_callback_user_data = stopped_data;
    return whisper_full_with_state(context, state, params, samples, count);
}

// The Neural Engine encoder loads whatever library an environment variable
// names. Rebost builds without it.
whisper_aneforge_context * whisper_aneforge_init(const char *) { return nullptr; }
void whisper_aneforge_encode(whisper_aneforge_context *, int64_t, int64_t, const float *, float *) {}
void whisper_aneforge_free(whisper_aneforge_context *) {}

}
