// File-only, single-thread inference. Output columns are specified in README.md.
#include <onnxruntime_cxx_api.h>
#include <kiss_fftr.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <stdexcept>
#include <string>
#include <time.h>
#include <vector>

using Samples = std::vector<float>;
using Shape = std::vector<int64_t>;

double milliseconds(clockid_t clock) {
    timespec t{};
    if (clock_gettime(clock, &t)) throw std::runtime_error("clock");
    return 1000.0 * t.tv_sec + t.tv_nsec / 1e6;
}

struct Graph {
    Ort::Session session;
    Ort::MemoryInfo memory{Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault)};
    std::vector<std::string> inputs, outputs;
    std::vector<const char*> in, out;
    std::vector<Samples> data;
    std::vector<Ort::Value> tensors;
    Graph(Ort::Env& env, const Ort::SessionOptions& options, const char* path, bool streaming)
        : session(env, path, options) {
        Ort::AllocatorWithDefaultOptions allocator;
        for (size_t i=0; i<session.GetInputCount(); ++i) {
            inputs.emplace_back(session.GetInputNameAllocated(i, allocator).get());
            Shape shape = session.GetInputTypeInfo(i).GetTensorTypeAndShapeInfo().GetShape();
            if (!streaming && shape == Shape{-1,80,800}) shape[0]=1;
            size_t count=1;
            for (auto n:shape) {
                if (n<=0) throw std::runtime_error("shape");
                count*=static_cast<size_t>(n);
            }
            data.emplace_back(count, 0);
            tensors.emplace_back(Ort::Value::CreateTensor<float>(memory,data.back().data(),count,shape.data(),shape.size()));
        }
        if (inputs.front() != (streaming ? "audio" : "input_features")) throw std::runtime_error("input");
        outputs.push_back(streaming ? "probs" : session.GetOutputNameAllocated(0,allocator).get());
        for (size_t i=1; i<inputs.size(); ++i) outputs.push_back("new_"+inputs[i]);
        for (const auto& name:inputs) in.push_back(name.c_str());
        for (const auto& name:outputs) out.push_back(name.c_str());
    }
    float run() {
        auto results=session.Run(Ort::RunOptions{nullptr},in.data(),tensors.data(),in.size(),out.data(),out.size());
        for (size_t i=1; i<results.size(); ++i) {
            if (results[i].GetTensorTypeAndShapeInfo().GetElementCount()!=data[i].size())
                throw std::runtime_error("state");
            std::copy_n(results[i].GetTensorData<float>(),data[i].size(),data[i].begin());
        }
        auto& first=results[0];
        float p=first.GetTensorData<float>()[first.GetTensorTypeAndShapeInfo().GetElementCount()-1];
        if (!(p>=0 && p<=1)) throw std::runtime_error("probability");
        return p;
    }
};

struct WhisperMel {
    std::array<float,400> window{}, frame{};
    std::array<kiss_fft_cpx,201> spectrum{};
    std::array<float,201> power{};
    std::array<std::vector<std::pair<int,float>>,80> bands;
    kiss_fftr_cfg fft=kiss_fftr_alloc(400,0,nullptr,nullptr);
    WhisperMel() {
        if (!fft) throw std::bad_alloc();
        // The final 80*201 floats in the pinned little-endian .npy are its C-order matrix.
        std::ifstream file("mel_80.npy",std::ios::binary);
        file.seekg(-static_cast<std::streamoff>(80*201*sizeof(float)),std::ios::end);
        for (auto& band:bands) for (int bin=0;bin<201;++bin) {
            float weight;
            if (!file.read(reinterpret_cast<char*>(&weight),sizeof(weight))) throw std::runtime_error("mel");
            if (weight!=0) band.emplace_back(bin,weight);
        }
        for (int i=0;i<400;++i) window[i]=0.5-0.5*std::cos(2.0*std::acos(-1.0)*i/400);
    }
    ~WhisperMel(){free(fft);}
    void extract(const Samples& audio,Samples& destination) {
        if (audio.size()!=128000 || destination.size()!=64000) throw std::runtime_error("size");
        float top=-10;
        for (int t=0;t<800;++t) {
            for (int j=0;j<400;++j) {
                int s=std::abs(t*160+j-200);
                if(s>=128000) s=255998-s;
                frame[j]=audio[s]*window[j];
            }
            kiss_fftr(fft,frame.data(),spectrum.data());
            for(size_t b=0;b<power.size();++b) power[b]=spectrum[b].r*spectrum[b].r+spectrum[b].i*spectrum[b].i;
            for(size_t m=0;m<bands.size();++m) {
                float sum=0;
                for(auto [b,w]:bands[m]) sum+=power[b]*w;
                float x=std::log10(std::max(sum,1e-10f));
                destination[m*800+t]=x;
                top=std::max(top,x);
            }
        }
        for(auto& x:destination) x=(std::max(x,top-8)+4)/4;
    }
};

double percentile(std::vector<double> v,double q){
    std::sort(v.begin(),v.end());
    double at=(v.size()-1)*q;
    size_t i=static_cast<size_t>(at);
    return v[i]+(at-i)*(v[std::min(i+1,v.size()-1)]-v[i]);
}

template<class F> void measure(int cpu,int model,int n,F&& call){
    for(int i=0;i<8;++i) call();
    std::vector<double> c,w;
    float result=0;
    for(int i=0;i<n;++i){
        double wall=milliseconds(CLOCK_MONOTONIC),used=milliseconds(CLOCK_PROCESS_CPUTIME_ID);
        result=call();
        c.push_back(milliseconds(CLOCK_PROCESS_CPUTIME_ID)-used);
        w.push_back(milliseconds(CLOCK_MONOTONIC)-wall);
    }
    std::printf("%d %d %d %.3f %.3f %.3f %.3f %.8f\n",cpu,model,n,percentile(c,.5),percentile(c,.9),percentile(w,.5),percentile(w,.9),result);
}

int main(int argc,char** argv) try {
    if (argc!=2) return 2;
    int cpu=std::stoi(argv[1]);
    Ort::Env env(ORT_LOGGING_LEVEL_FATAL,"bench");
    env.DisableTelemetryEvents();
    Ort::SessionOptions options;
    options.SetIntraOpNumThreads(1); options.SetInterOpNumThreads(1);
    options.SetExecutionMode(ExecutionMode::ORT_SEQUENTIAL);
    Graph stream(env,options,"p99.onnx",true), pause(env,options,"scicom.onnx",false);
    Samples audio(128000);
    uint32_t rng=9658;
    for(size_t i=0;i<audio.size()-6400;++i){
        rng=1664525u*rng+1013904223u;
        audio[i]=(static_cast<int>(rng>>16)-32768)/262144.0f;
    }
    if(stream.data[0].size()!=2560) return 3;
    std::copy_n(audio.begin(),2560,stream.data[0].begin());
    WhisperMel mel;
    measure(cpu,1,200,[&]{return stream.run();});
    measure(cpu,2,40,[&]{mel.extract(audio,pause.data[0]);return pause.run();});
    return 0;
} catch (...) {return 1;}
