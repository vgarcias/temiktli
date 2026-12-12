<%@ Page Title="Contenido" Language="C#" MasterPageFile="~/Site.Master" AutoEventWireup="true" CodeBehind="Contenido.aspx.cs" Inherits="Sitio.Contenido" %>
<asp:Content ID="Cabecera" ContentPlaceHolderID="head" runat="server">
    <h1>Uno</h1>
</asp:Content>
<asp:Content ID="Cuerpo" ContentPlaceHolderID="MainContent" runat="server">
    <h2>Noticias</h2>
    <p>Un párrafo con las noticias de la semana.</p>
    <p>Otro párrafo, con <b>negrita</b>.</p>
</asp:Content>
