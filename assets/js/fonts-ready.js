// document.fonts.ready: in Servo 0.9 la promessa può non risolversi mai (lo stato resta
// "loading"). Molti siti aspettano i font prima di mostrare il contenuto (home di GitHub,
// animazioni GSAP): restavano vuoti. Qui la promessa si risolve con quella vera oppure,
// al più tardi, poco dopo il caricamento della pagina.
(function(){try{
var fs=document.fonts;if(!fs)return;var P=Object.getPrototypeOf(fs);
var rd=Object.getOwnPropertyDescriptor(P,'ready'),sd=Object.getOwnPropertyDescriptor(P,'status');
if(!rd||!rd.get)return;
var done=false,res,p=new Promise(function(r){res=r});
function fin(){if(done)return;done=true;res(document.fonts)}
try{rd.get.call(fs).then(fin,fin)}catch(e){}
Object.defineProperty(P,'ready',{configurable:true,enumerable:true,get:function(){return p}});
if(sd&&sd.get)Object.defineProperty(P,'status',{configurable:true,enumerable:true,get:function(){return done?'loaded':sd.get.call(this)}});
addEventListener('load',function(){setTimeout(fin,250)});
setTimeout(fin,4000);
}catch(e){}})();
