#include <oboe/Oboe.h>
#include <atomic>
#include <algorithm>
#include <cmath>

class CaliberOboeEngine : public oboe::AudioStreamDataCallback {
public:
    oboe::Result start(int32_t sampleRate = 48000, int32_t framesPerBurst = 240) {
        oboe::AudioStreamBuilder builder;
        builder.setDirection(oboe::Direction::Input)
               ->setPerformanceMode(oboe::PerformanceMode::LowLatency)
               ->setSharingMode(oboe::SharingMode::Exclusive)
               ->setFormat(oboe::AudioFormat::Float)
               ->setChannelCount(oboe::ChannelCount::Mono)
               ->setSampleRate(sampleRate)
               ->setFramesPerCallback(framesPerBurst)
               ->setDataCallback(this);

        oboe::Result res = builder.openStream(stream_);
        if (res != oboe::Result::OK) {
            builder.setSharingMode(oboe::SharingMode::Shared);
            res = builder.openStream(stream_);
            if (res != oboe::Result::OK) return res;
        }
        return stream_->requestStart();
    }

    oboe::DataCallbackResult onAudioReady(oboe::AudioStream*, void* audioData, int32_t numFrames) override {
        const auto* samples = static_cast<const float*>(audioData);
        float peak = 0.0f;
        for (int32_t i = 0; i < numFrames; ++i) {
            peak = std::max(peak, std::fabs(samples[i]));
        }
        lastPeak_.store(peak, std::memory_order_release);
        return oboe::DataCallbackResult::Continue;
    }

private:
    std::shared_ptr<oboe::AudioStream> stream_;
    std::atomic<float> lastPeak_{0.0f};
};
