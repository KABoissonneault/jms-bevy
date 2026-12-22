<?xml version="1.0" encoding="UTF-8"?>
<tileset version="1.11" tiledversion="1.12.2" name="TestWallTile" tilewidth="32" tileheight="32" tilecount="256" columns="16">
 <tileoffset x="0" y="12"/>
 <image source="../sprites/tilemaps/test_wall_tiles.png" width="512" height="512"/>
 <tile id="0" type="jms::plugins::tiling::TileType"/>
 <tile id="1" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::TileState:::Variant" value="Obstructed"/>
    </properties>
   </property>
  </properties>
 </tile>
 <tile id="2" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="state" type="class" propertytype="jms::components::tile::TileState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::TileState:::Variant" value="Obstructed"/>
    </properties>
   </property>
  </properties>
 </tile>
 <tile id="3" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="state" type="class" propertytype="jms::components::tile::TileState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::TileState:::Variant" value="Obstructed"/>
    </properties>
   </property>
  </properties>
 </tile>
 <tile id="4" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="state" type="class" propertytype="jms::components::tile::TileState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::TileState:::Variant" value="Obstructed"/>
    </properties>
   </property>
  </properties>
 </tile>
 <tile id="5" type="jms::plugins::tiling::TileType"/>
 <tile id="6" type="jms::plugins::tiling::TileType"/>
 <tile id="16" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="17" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="18" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="19" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="20" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="21" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="22" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="south" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="south_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="32" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="33" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="34" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="35" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="36" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="37" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north_east" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
 <tile id="38" type="jms::plugins::tiling::TileType">
  <properties>
   <property name="north" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="north_west" type="class" propertytype="jms::components::tile::EdgeState">
    <properties>
     <property name=":variant" propertytype="jms::components::tile::EdgeState:::Variant" value="Blocked"/>
    </properties>
   </property>
   <property name="state" type="class" propertytype="jms::components::tile::TileState"/>
  </properties>
 </tile>
</tileset>
