const sherpa = require("sherpa-onnx-node");
const dir = "sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/";
const sampleRate = 16000;
const asr = new sherpa.OnlineRecognizer({
 featConfig:{sampleRate,featureDim:80},
 modelConfig:{transducer:{encoder:dir+"encoder.onnx",decoder:dir+"decoder.onnx",joiner:dir+"joiner.onnx"},tokens:dir+"tokens.txt",numThreads:2,provider:"cpu"},
 decodingMethod:"greedy_search"
});
const speaker = new sherpa.SpeakerEmbeddingExtractor({model:"speaker.onnx",numThreads:2,provider:"cpu"});
const noise = new sherpa.OnlineSpeechDenoiser({model:{gtcrn:{model:"noise.onnx"},numThreads:1,provider:"cpu"}});
let stream, voice, size;
function reset() {
 stream=asr.createStream(); voice=speaker.createStream(); size=0; noise.reset();
}
function feed(samples) {
 if(!samples?.length) return;
 const frame={samples,sampleRate};
 stream.acceptWaveform(frame); voice.acceptWaveform(frame); size+=samples.length;
 while(asr.isReady(stream)) asr.decode(stream);
}
function processFrame({pcm,finish,clear,clean,identify,enrolled}) {
 if(clear) {reset(); return {};}
 if(pcm) {
  const samples=Float32Array.from(pcm);
  feed(clean ? noise.run({samples,sampleRate}).samples : samples);
 }
 if(!finish) return {text:asr.getResult(stream).text};
 if(clean) feed(noise.flush().samples);
 voice.inputFinished();
 stream.acceptWaveform({sampleRate,samples:new Float32Array(20000)});
 stream.inputFinished();
 while(asr.isReady(stream)) asr.decode(stream);
 const minSamples=enrolled ? 3200 : 8000;
 const embedding=identify && size>=minSamples && speaker.isReady(voice) ? Array.from(speaker.compute(voice)) : [];
 const text=asr.getResult(stream).text;
 reset();
 return {text,embedding};
}
reset();
if(process.argv.includes("--test")){
 const {samples}=sherpa.readWave(dir+"test_wavs/0.wav");
 let partial="";
 for(let i=0;i<samples.length;i+=1600){
  partial=processFrame({pcm:samples.slice(i,i+1600),clean:true}).text || partial;
 }
 const {text,embedding}=processFrame({finish:true,clean:true,identify:true});
 console.log({partial,text,dimensions:embedding.length});
 if(!partial || !text || !embedding.length || !embedding.every(Number.isFinite)) process.exitCode=1;
} else {
 require("readline").createInterface({input:process.stdin}).on("line", line=>{
  console.log(JSON.stringify(processFrame(JSON.parse(line))));
 });
}

