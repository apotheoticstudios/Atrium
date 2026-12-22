-- Synthetic Skyrim SE catalogue. No corresponding archives or game files.
INSERT INTO variants (id, mod_id, name, version, category, author) VALUES
  ('sky-2','sky','Aether Skies','2.4.1','Weather','Meridian'),
  ('sky-1','sky','Aether Skies','1.8.0','Weather','Meridian'),
  ('pine-3','pine','Pines of the North','3.1.0','Environment','Silvan'),
  ('pine-2','pine','Pines of the North','2.9.0','Environment','Silvan'),
  ('stone','stone','Nordic Stonework','1.2.0','Textures','RuneForge'),
  ('rivers','rivers','Glacial Waters','4.0.3','Environment','Rime'),
  ('ember','ember','Emberlight','1.5.2','Lighting','Lumen'),
  ('audio','audio','Echoes of the Reach','2.0.0','Audio','Hearth'),
  ('map','map','Cartographer’s Atlas','1.0.2','Interface','Northstar'),
  ('camp','camp','Wanderer’s Camp','3.2.1','Gameplay','Hearth'),
  ('blades','blades','Tempered Steel','1.1.0','Weapons','RuneForge'),
  ('stars','stars','Winter Constellations','1.7.0','Weather','Meridian'),
  ('frost','frost','Frostfall Trails','2.3.4','Textures','Silvan'),
  ('lanterns','lanterns','Lanterns at Dusk','1.0.4','Lighting','Lumen');

INSERT INTO profiles (id, name) VALUES ('north','Northern Wilds'), ('light','Vanilla Plus');
INSERT INTO profile_mods VALUES
  ('north',0,'sky-2',1), ('north',1,'pine-3',1), ('north',2,'stone',1),
  ('north',3,'rivers',1), ('north',4,'ember',1), ('north',5,'audio',0),
  ('north',6,'map',1), ('north',7,'camp',1), ('north',8,'blades',0),
  ('light',0,'map',1), ('light',1,'sky-1',1), ('light',2,'audio',1);
UPDATE settings SET selected_id = 'north' WHERE singleton = 1;
