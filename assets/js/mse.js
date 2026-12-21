// Media Source Extensions per Servo. MediaSource e SourceBuffer sono scritti qui, con il
// comportamento che si aspettano i lettori come quello di YouTube (eventi, updating, buffered);
// i byte passano all'elemento <video> con i metodi renvoMse* aggiunti da Renvo a Servo, che
// unisce le tracce fMP4 e le dà a GStreamer. Si accettano solo MP4 (H.264 e AAC): così i siti
// scelgono un formato che il lettore sa unire.
(function(){
'use strict';
var MP=window.HTMLMediaElement&&HTMLMediaElement.prototype;
if(window.MediaSource||!MP||typeof MP.renvoMseAttach!=='function')return;

function later(f){Promise.resolve().then(f)}
function fire(t,n){var e=new Event(n);t.dispatchEvent(e);var h=t['on'+n];if(typeof h==='function'){try{h.call(t,e)}catch(x){setTimeout(function(){throw x})}}}
function ranges(flat){
  var r=[];for(var i=0;i+1<flat.length;i+=2)r.push([flat[i],flat[i+1]]);
  return{length:r.length,start:function(i){if(i>=r.length)throw new DOMException('','IndexSizeError');return r[i][0]},
    end:function(i){if(i>=r.length)throw new DOMException('','IndexSizeError');return r[i][1]}};
}
function parseType(type){
  var m=/^\s*(audio|video)\/([\w.+-]+)\s*(?:;\s*codecs\s*=\s*"?([^"]*)"?)?/i.exec(String(type||''));
  if(!m)return null;
  return{kind:m[1].toLowerCase(),container:m[2].toLowerCase(),codecs:(m[3]||'').split(',').map(function(c){return c.trim().toLowerCase()}).filter(Boolean)};
}
function supported(type){
  var t=parseType(type);
  if(!t||t.container!=='mp4')return false;
  return t.codecs.every(function(c){return /^(avc1|avc3|mp4a)(\.|$)/.test(c)});
}

function SourceBufferList(){var et=new EventTarget();et.length=0;return et}
function listSet(list,arr){
  for(var i=0;i<Math.max(arr.length,list.length);i++){if(i<arr.length)list[i]=arr[i];else delete list[i]}
  list.length=arr.length;
}

function SourceBuffer(ms,index,type){
  var sb=new EventTarget();
  Object.setPrototypeOf(sb,SourceBuffer.prototype);
  sb._ms=ms;sb._index=index;sb._flat=[];sb._offset=0;sb._queue=[];
  sb.updating=false;sb.mode='segments';sb.appendWindowStart=0;sb.appendWindowEnd=Infinity;
  sb.onupdatestart=sb.onupdate=sb.onupdateend=sb.onerror=sb.onabort=null;
  return sb;
}
SourceBuffer.prototype=Object.create(EventTarget.prototype,{
  buffered:{get:function(){return ranges(this._flat)},configurable:true},
  timestampOffset:{get:function(){return this._offset},set:function(v){
    if(this.updating)throw new DOMException('Aggiornamento in corso','InvalidStateError');
    this._offset=+v||0;var el=this._ms._el;if(el&&this._ms._attached)el.renvoMseSetTimestampOffset(this._index,this._offset)},configurable:true}
});
SourceBuffer.prototype.constructor=SourceBuffer;
SourceBuffer.prototype._run=function(work,name){
  var sb=this;
  if(sb.updating)throw new DOMException('Aggiornamento in corso','InvalidStateError');
  if(sb._ms.readyState==='closed')throw new DOMException('MediaSource chiusa','InvalidStateError');
  if(sb._ms.readyState==='ended'){sb._ms.readyState='open';fire(sb._ms,'sourceopen')}
  sb.updating=true;fire(sb,'updatestart');
  setTimeout(function(){
    if(!sb.updating)return;
    var ok=true;
    try{work()}catch(e){ok=false;try{console.warn('Renvo MSE '+name+': '+e)}catch(_){}}
    sb.updating=false;
    if(ok){fire(sb,'update')}else{fire(sb,'error')}
    fire(sb,'updateend');
  },0);
};
SourceBuffer.prototype.appendBuffer=function(data){
  var sb=this,ms=sb._ms;
  var buf=data instanceof ArrayBuffer?data.slice(0):data.buffer.slice(data.byteOffset,data.byteOffset+data.byteLength);
  sb._run(function(){
    ms._attach();
    if(sb._offset)ms._el.renvoMseSetTimestampOffset(sb._index,sb._offset);
    sb._flat=ms._el.renvoMseAppend(sb._index,buf);
  },'appendBuffer');
};
SourceBuffer.prototype.remove=function(start,end){
  var sb=this,ms=sb._ms;
  sb._run(function(){if(ms._attached)sb._flat=ms._el.renvoMseRemove(sb._index,+start,+end)},'remove');
};
SourceBuffer.prototype.abort=function(){
  if(this.updating){this.updating=false;fire(this,'abort');fire(this,'updateend')}
  if(this._ms._attached)this._ms._el.renvoMseAbort(this._index);
  this.appendWindowStart=0;this.appendWindowEnd=Infinity;
};
SourceBuffer.prototype.changeType=function(type){
  if(!supported(type))throw new DOMException('Formato non supportato','NotSupportedError');
};

var urls=new Map();
function MediaSource(){
  if(!(this instanceof MediaSource))throw new TypeError("Costruttore 'MediaSource' senza new");
  var ms=new EventTarget();
  Object.setPrototypeOf(ms,MediaSource.prototype);
  ms.readyState='closed';ms._duration=NaN;ms._el=null;ms._attached=false;ms._buffers=[];
  ms.sourceBuffers=SourceBufferList();ms.activeSourceBuffers=SourceBufferList();
  ms.onsourceopen=ms.onsourceended=ms.onsourceclose=null;
  return ms;
}
MediaSource.prototype=Object.create(EventTarget.prototype,{
  duration:{get:function(){return this.readyState==='closed'?NaN:this._duration},set:function(v){
    v=+v;if(isNaN(v)||v<0)throw new TypeError('Durata non valida');
    if(this.readyState!=='open')throw new DOMException('MediaSource non aperta','InvalidStateError');
    this._duration=v;if(this._attached)this._el.renvoMseSetDuration(v);
    if(this._el)fire(this._el,'durationchange')},configurable:true}
});
MediaSource.prototype.constructor=MediaSource;
MediaSource.isTypeSupported=supported;
MediaSource.canConstructInDedicatedWorker=false;
MediaSource.prototype.addSourceBuffer=function(type){
  if(!supported(type))throw new DOMException('Formato non supportato: '+type,'NotSupportedError');
  if(this.readyState!=='open')throw new DOMException('MediaSource non aperta','InvalidStateError');
  if(this._attached)throw new DOMException('Troppe tracce','QuotaExceededError');
  var sb=SourceBuffer(this,this._buffers.length,type);
  this._buffers.push(sb);
  listSet(this.sourceBuffers,this._buffers);listSet(this.activeSourceBuffers,this._buffers);
  fire(this.sourceBuffers,'addsourcebuffer');
  return sb;
};
MediaSource.prototype.removeSourceBuffer=function(sb){
  var i=this._buffers.indexOf(sb);if(i<0)throw new DOMException('','NotFoundError');
  if(sb.updating)sb.abort();
  this._buffers.splice(i,1);listSet(this.sourceBuffers,this._buffers);listSet(this.activeSourceBuffers,this._buffers);
  fire(this.sourceBuffers,'removesourcebuffer');
};
MediaSource.prototype.endOfStream=function(){
  if(this.readyState!=='open')throw new DOMException('MediaSource non aperta','InvalidStateError');
  this.readyState='ended';
  if(this._attached)this._el.renvoMseEndOfStream();
  fire(this,'sourceended');
};
MediaSource.prototype.setLiveSeekableRange=function(){};
MediaSource.prototype.clearLiveSeekableRange=function(){};
// Il lettore nativo parte quando conosce tutte le tracce: alla prima appendBuffer.
MediaSource.prototype._attach=function(){
  if(this._attached||!this._el)return;
  this._attached=true;
  this._el.renvoMseAttach(this._buffers.length);
  if(!isNaN(this._duration))this._el.renvoMseSetDuration(this._duration);
};
MediaSource.prototype._detach=function(){
  var el=this._el;if(!el)return;
  if(this._attached)el.renvoMseDetach();
  this._attached=false;this._el=null;el._renvoMs=null;
  this.readyState='closed';
  this._buffers.forEach(function(sb){sb._flat=[]});
  fire(this,'sourceclose');
};
window.MediaSource=MediaSource;
window.SourceBuffer=SourceBuffer;
window.SourceBufferList=SourceBufferList;

var createURL=URL.createObjectURL,revokeURL=URL.revokeObjectURL;
URL.createObjectURL=function(obj){
  if(obj instanceof MediaSource){
    var u='blob:'+location.origin+'/'+(crypto.randomUUID?crypto.randomUUID():Math.random().toString(36).slice(2));
    urls.set(u,obj);return u;
  }
  return createURL.apply(URL,arguments);
};
URL.revokeObjectURL=function(u){if(urls.has(u)){urls.delete(u);return}return revokeURL.apply(URL,arguments)};

var srcDesc=Object.getOwnPropertyDescriptor(MP,'src');
var curDesc=Object.getOwnPropertyDescriptor(MP,'currentSrc');
var durDesc=Object.getOwnPropertyDescriptor(MP,'duration');
var loadFn=MP.load,setAttr=Element.prototype.setAttribute,remAttr=Element.prototype.removeAttribute;
function attach(el,u){
  var ms=urls.get(String(u));
  if(el._renvoMs&&el._renvoMs!==ms)el._renvoMs._detach();
  if(!ms)return false;
  if(ms._el&&ms._el!==el)ms._detach();
  el._renvoMs=ms;el._renvoMsUrl=String(u);ms._el=el;
  later(function(){if(ms._el===el&&ms.readyState==='closed'){ms.readyState='open';fire(ms,'sourceopen')}});
  return true;
}
Object.defineProperty(MP,'src',{configurable:true,enumerable:true,
  get:function(){return this._renvoMs?this._renvoMsUrl:srcDesc.get.call(this)},
  set:function(v){if(attach(this,v))return;srcDesc.set.call(this,v)}});
Object.defineProperty(MP,'currentSrc',{configurable:true,enumerable:true,
  get:function(){return this._renvoMs?this._renvoMsUrl:curDesc.get.call(this)}});
Object.defineProperty(MP,'duration',{configurable:true,enumerable:true,
  get:function(){var ms=this._renvoMs;if(ms)return ms.readyState==='closed'?NaN:ms._duration;return durDesc.get.call(this)}});
MP.load=function(){if(this._renvoMs)this._renvoMs._detach();return loadFn.apply(this,arguments)};
Element.prototype.setAttribute=function(n,v){
  if(this instanceof HTMLMediaElement&&String(n).toLowerCase()==='src'&&attach(this,v))return;
  return setAttr.apply(this,arguments);
};
Element.prototype.removeAttribute=function(n){
  if(this instanceof HTMLMediaElement&&String(n).toLowerCase()==='src'&&this._renvoMs)this._renvoMs._detach();
  return remAttr.apply(this,arguments);
};
if(window.HTMLVideoElement&&!HTMLVideoElement.prototype.getVideoPlaybackQuality){
  HTMLVideoElement.prototype.getVideoPlaybackQuality=function(){
    return{creationTime:performance.now(),totalVideoFrames:0,droppedVideoFrames:0,corruptedVideoFrames:0};
  };
}
})();
