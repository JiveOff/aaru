// Menu commun aux trois pages de la maquette.
const NAV=[['overview','accueil.html','Overview','','M2 6.500 7 2l5 4.500V12H2zM5.500 12V8.500h3V12'],
['fight','','Current fight','','M1 7h3l2-5 2 10 2-5h3'],
['characters','personnages.html','Characters','104','M5 7a2.4 2.4 0 1 0 0-5 2.4 2.4 0 0 0 0 5M1 12c0-2 2-3 4-3s4 1 4 3M9.5 2.3a2.4 2.4 0 0 1 0 4.4M11 9.4c1.3.5 2 1.3 2 2.6'],
['artifacts','pages.html','Artifacts','1,412','M7 1.500l4.500 3v5L7 12.500 2.500 9.500v-5z'],
['achievements','pages.html#achievements','Achievements','1,700','M4 2h6v4a3 3 0 0 1-6 0zM7 9v3M4.500 12h5M4 3H2c0 2 1 3 2 3M10 3h2c0 2-1 3-2 3'],
['discord','','Discord presence','on','M7 13s4.500-3.500 4.500-7a4.500 4.500 0 0 0-9 0c0 3.500 4.500 7 4.500 7'],
['settings','','Settings','','M2 4h10M2 10h10M5 2.500v3M9 8.500v3']];
function menu(on){const n=document.getElementById('nav');
n.innerHTML=NAV.map(([k,u,t,c,d])=>`<div class="${k==on?'on':''}" data-u="${u}" style="cursor:${u?'pointer':'default'}"><svg><path d="${d}"/></svg>${t}<span>${c}</span></div>`).join('');
n.onclick=e=>{const d=e.target.closest('div[data-u]');if(d&&d.dataset.u){const same=d.dataset.u.split('#')[0]==location.pathname.split('/').pop();location.href=d.dataset.u;if(same)location.reload()}}}
