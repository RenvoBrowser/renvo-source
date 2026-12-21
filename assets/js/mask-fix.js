// Icone disegnate con `mask-image` (MDN, Wikipedia, molti siti): Servo legge la proprietà
// ma non la disegna, quindi resta solo lo sfondo pieno, un quadrato. Per ogni regola CSS
// con una maschera SVG si crea un'immagine SVG già colorata con il colore di sfondo
// dell'elemento e la si usa come sfondo al posto della maschera.
(function(){
if(window.__renvoMask)return;window.__renvoMask=1;
var seen={},svgs={},out=null,css=[],vars=[],mark=0;
function split(sel){var out=[],d=0,cur='';for(var i=0;i<sel.length;i++){var ch=sel[i];if(ch==='('||ch==='[')d++;else if(ch===')'||ch===']')d--;if(ch===','&&d===0){out.push(cur);cur=''}else cur+=ch}out.push(cur);return out}
function sz(v){v=(v||'').trim();return !v||v==='auto'||v==='auto auto'||v==='initial'?'contain':v}
function urlOf(v){var m=/url\(\s*(['"]?)(.*?)\1\s*\)/.exec(v||'');return m?m[2]:null}
function walk(list,base,acc){
 for(var i=0;i<list.length;i++){var r=list[i];
  if(r.cssRules&&!r.style){try{walk(r.cssRules,base,acc)}catch(e){}continue}
  if(!r.style||!r.selectorText)continue;
  var v=r.style.getPropertyValue('mask-image')||r.style.getPropertyValue('-webkit-mask-image')||
   ((r.style.getPropertyValue('mask')||r.style.getPropertyValue('-webkit-mask')).indexOf('var(')>=0?'var(':'');
  if(!v)continue;
  if(v.indexOf('var(')>=0||v.indexOf('gradient(')>=0){vars.push(r.selectorText);continue}
  if(v.indexOf('url(')<0)continue;
  var u=urlOf(v);if(!u)continue;
  try{u=new URL(u,base).href}catch(e){continue}
  acc.push({sel:r.selectorText,url:u,size:r.style.getPropertyValue('mask-size')||r.style.getPropertyValue('-webkit-mask-size'),
   pos:r.style.getPropertyValue('mask-position')||r.style.getPropertyValue('-webkit-mask-position'),
   rep:r.style.getPropertyValue('mask-repeat')||r.style.getPropertyValue('-webkit-mask-repeat')});
 }
}
function collect(){var acc=[],s=document.styleSheets;for(var i=0;i<s.length;i++){var sh=s[i];if(sh.ownerNode&&sh.ownerNode.id==='renvo-mask')continue;var rules;try{rules=sh.cssRules}catch(e){continue}if(rules)walk(rules,sh.href||location.href,acc)}return acc}
function colorFor(sel){
 var parts=split(sel),i,p,m,el,cs;
 for(i=0;i<parts.length;i++){p=parts[i].trim();m=/(::?(before|after))\s*$/.exec(p);var base=m?p.slice(0,m.index):p;
  try{el=document.querySelector(base||'*')}catch(e){el=null}
  if(!el)continue;cs=getComputedStyle(el,m?'::'+m[2]:null);
  var c=cs&&cs.backgroundColor;if(c&&c!=='transparent'&&c!=='rgba(0, 0, 0, 0)')return c;
  if(cs&&cs.color)return cs.color}
 return null}
function tint(text,color){
 var a=text.indexOf('<svg');if(a<0)return null;var b=text.indexOf('>',a);var z=text.lastIndexOf('</svg>');if(b<0||z<0)return null;
 var head=text.slice(a,b+1);if(head.indexOf('xmlns=')<0)head=head.replace('<svg','<svg xmlns="http://www.w3.org/2000/svg"');
 var f='<defs><filter id="renvo-tint" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB"><feFlood flood-color="'+color+'"/><feComposite in2="SourceGraphic" operator="in"/></filter></defs>';
 return head+f+'<g filter="url(#renvo-tint)">'+text.slice(b+1,z)+'</g></svg>'}
function getSvg(u,cb){
 if(svgs[u]!==undefined){if(svgs[u]!==null&&typeof svgs[u]!=='object')cb(svgs[u]);else if(svgs[u])svgs[u].push(cb);return}
 svgs[u]=[cb];
 var done=function(t){var w=svgs[u];svgs[u]=t||null;if(t&&w)w.forEach(function(f){f(t)})};
 if(u.indexOf('data:')===0){try{var i=u.indexOf(',');var meta=u.slice(5,i),body=u.slice(i+1);
  done(/;base64/.test(meta)?atob(body):decodeURIComponent(body))}catch(e){done(null)}return}
 fetch(u).then(function(r){var t=r.headers.get('content-type')||'';return r.ok&&(t.indexOf('svg')>=0||/\.svg(\?|#|$)/i.test(u))?r.text():null}).then(done,function(){done(null)})}
function emit(){if(!out){out=document.createElement('style');out.id='renvo-mask';(document.head||document.documentElement).appendChild(out)}out.textContent=css.join('\n')}
// Regole con la maschera in una variabile CSS: l'indirizzo cambia elemento per elemento, quindi
// si legge il valore calcolato su ogni elemento e lo si marca con un attributo.
function perElement(sel){
 split(sel).forEach(function(p){p=p.trim();var m=/(::?(before|after))\s*$/.exec(p);var base=m?p.slice(0,m.index):p,pseudo=m?'::'+m[2]:'';
  var els;try{els=document.querySelectorAll(base||'*')}catch(e){return}
  for(var i=0;i<els.length&&i<300;i++){var el=els[i],cs=getComputedStyle(el,pseudo||null);if(!cs)continue;
   var mv=cs.getPropertyValue('mask-image')||cs.getPropertyValue('-webkit-mask-image')||'';
   var u=urlOf(mv);
   if(!u&&mv.indexOf('gradient(')>=0){gradient(el,pseudo,cs,mv);continue}
   if(!u)continue;
   try{u=new URL(u,location.href).href}catch(e){continue}
   var c=cs.backgroundColor;if(!c||c==='transparent'||c==='rgba(0, 0, 0, 0)')c=cs.color;
   var id=el.getAttribute('data-renvo-mask');if(!id){id='m'+(++mark);el.setAttribute('data-renvo-mask',id)}
   var key='el|'+id+pseudo+'|'+u;if(seen[key])continue;seen[key]=1;
   (function(sel,u,c,cs){getSvg(u,function(text){var t=tint(text,c);if(!t)return;
    var data='data:image/svg+xml,'+encodeURIComponent(t).replace(/'/g,'%27');
    css.push(sel+"{background-image:url('"+data+"')!important;background-color:transparent!important;background-size:"+sz(cs.getPropertyValue('mask-size'))+
     "!important;background-repeat:no-repeat!important;background-position:"+(cs.getPropertyValue('mask-position')||'center')+"!important}");emit()})})('[data-renvo-mask="'+id+'"]'+pseudo,u,c,{getPropertyValue:function(n){return cs.getPropertyValue(n)}});
  }})}
// Maschera a gradiente (sfumatura alla fine di un testo): lo sfondo diventa lo stesso
// gradiente, con il colore dello sfondo e la trasparenza della maschera.
function gradient(el,pseudo,cs,mv){
 var bg=cs.backgroundColor,m=/rgba?\(([^)]+)\)/.exec(bg);if(!m)return;var c=m[1].split(',').map(function(x){return x.trim()});if(c.length===4&&parseFloat(c[3])===0)return;
 var g=mv.replace(/rgba?\(([^)]+)\)/g,function(all,inner){var p=inner.split(',').map(function(x){return x.trim()});var a=p.length===4?parseFloat(p[3]):1;return 'rgba('+c[0]+', '+c[1]+', '+c[2]+', '+a+')'});
 var id=el.getAttribute('data-renvo-mask');if(!id){id='m'+(++mark);el.setAttribute('data-renvo-mask',id)}
 var key='g|'+id+pseudo;if(seen[key])return;seen[key]=1;
 css.push('[data-renvo-mask="'+id+'"]'+pseudo+'{background-image:'+g+'!important;background-color:transparent!important}');emit()}
function run(){
 vars=[];
 var list=collect();
 vars.forEach(perElement);
 list.forEach(function(it){
  var color=colorFor(it.sel);if(!color)return;
  var key=it.sel+'|'+it.url;if(seen[key])return;seen[key]=1;
  getSvg(it.url,function(text){var t=tint(text,color);if(!t)return;
   var data='data:image/svg+xml,'+encodeURIComponent(t).replace(/'/g,'%27');
   css.push(it.sel+"{background-image:url('"+data+"')!important;background-color:transparent!important;"+
    "background-size:"+sz(it.size)+"!important;background-repeat:"+(it.rep||'no-repeat')+"!important;"+
    "background-position:"+(it.pos||'center')+"!important}");
   emit()})})}
var t=0;function later(){if(t)return;t=setTimeout(function(){t=0;run()},400)}
function start(){run();setTimeout(run,1500);setTimeout(run,4000);
 try{new MutationObserver(function(ms){for(var i=0;i<ms.length;i++)for(var j=0;j<ms[i].addedNodes.length;j++){var n=ms[i].addedNodes[j];if(n.localName==='link'||n.localName==='style'){later();return}}}).observe(document.documentElement,{childList:true,subtree:true})}catch(e){}}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start);else start();
addEventListener('load',later);
})();
