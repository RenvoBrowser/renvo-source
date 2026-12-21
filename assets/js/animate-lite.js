// element.animate(): Servo 0.9 non ha le Web Animations complete. I siti che chiamano
// animate() senza controllare si fermavano con un errore. Questa versione minima porta
// subito l'elemento allo stato finale (se fill lo chiede) e risolve `finished`.
(function(){try{
if(typeof Element.prototype.animate==='function')return;
function last(kf){if(Array.isArray(kf))return kf.length?kf[kf.length-1]:{};var o={};for(var k in kf){var v=kf[k];o[k]=Array.isArray(v)?v[v.length-1]:v}return o}
Element.prototype.animate=function(kf,opt){
 var el=this,end=last(kf||{}),o=typeof opt==='object'&&opt?opt:{duration:+opt||0};
 var fill=o.fill||'auto',dur=Math.min(+o.duration||0,600)+(+o.delay||0),ls={},res;
 var a={id:o.id||'',playState:'running',pending:false,currentTime:0,startTime:0,playbackRate:1,effect:{target:el,getKeyframes:function(){return Array.isArray(kf)?kf:[]},getTiming:function(){return o},getComputedTiming:function(){return {progress:a.playState==='finished'?1:0}},updateTiming:function(){},setKeyframes:function(){}},timeline:document.timeline||null,onfinish:null,oncancel:null,onremove:null};
 a.finished=new Promise(function(r){res=r});a.ready=Promise.resolve(a);
 function apply(){for(var k in end){if(k==='offset'||k==='easing'||k==='composite')continue;try{el.style[k]=end[k]}catch(e){}}}
 function emit(t){var ev={type:t,target:a,currentTime:a.currentTime,timelineTime:null};if(typeof a['on'+t]==='function')a['on'+t](ev);(ls[t]||[]).slice().forEach(function(f){try{f.call(a,ev)}catch(e){}})}
 function finish(){if(a.playState!=='running')return;a.playState='finished';a.currentTime=+o.duration||0;if(fill==='forwards'||fill==='both')apply();res(a);emit('finish')}
 a.play=function(){if(a.playState==='finished')return;a.playState='running'};a.pause=function(){};a.reverse=function(){};a.persist=function(){};
 a.updatePlaybackRate=function(r){a.playbackRate=r};a.commitStyles=apply;a.finish=finish;
 a.cancel=function(){if(a.playState==='idle')return;a.playState='idle';emit('cancel')};
 a.addEventListener=function(t,f){(ls[t]=ls[t]||[]).push(f)};a.removeEventListener=function(t,f){ls[t]=(ls[t]||[]).filter(function(x){return x!==f})};
 setTimeout(finish,dur);return a};
// Costruttori usati da YouTube e da alcune librerie ("Animation is not defined").
if(typeof window.KeyframeEffect!=='function')window.KeyframeEffect=function(t,kf,o){this.target=t;this._kf=kf;this._o=o;this.getKeyframes=function(){return Array.isArray(kf)?kf:[]};this.getTiming=function(){return typeof o==='object'&&o?o:{duration:+o||0}};this.updateTiming=function(){};this.setKeyframes=function(k){kf=k;this._kf=k}};
if(typeof window.Animation!=='function')window.Animation=function(effect){if(effect&&effect.target)return effect.target.animate(effect._kf||{},effect._o);var p=Promise.resolve();return {effect:effect||null,playState:'idle',finished:p,ready:p,play:function(){},pause:function(){},cancel:function(){},finish:function(){},reverse:function(){},addEventListener:function(){},removeEventListener:function(){}}};
if(!Element.prototype.getAnimations)Element.prototype.getAnimations=function(){return []};
if(!document.getAnimations)document.getAnimations=function(){return []};
}catch(e){}})();
